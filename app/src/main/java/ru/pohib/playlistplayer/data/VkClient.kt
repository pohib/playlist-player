package ru.pohib.playlistplayer.data

import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.FormBody
import okhttp3.HttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONArray
import org.json.JSONObject
import java.net.URI
import java.net.URLEncoder
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

data class VkReference(val ownerId: String, val itemId: String, val accessKey: String? = null) {
    val canonicalPlaylistUrl: String
        get() = "https://m.vk.ru/audio_playlist${ownerId}_${itemId}" + (accessKey?.let { "/$it" } ?: "")
    val audioId: String get() = "${ownerId}_${itemId}" + (accessKey?.let { "_$it" } ?: "")
}

data class VkPlaylistImport(val title: String, val sourceUrl: String, val coverUrl: String?, val tracks: List<TrackEntity>)

/** VK metadata importer for individual tracks and public playlists. */
class VkClient {
    private val cookies = object : CookieJar {
        private val values = mutableMapOf<String, List<Cookie>>().apply {
            put("vk.ru", listOf(
                Cookie.Builder().name("remixaudio_show_alert_today").value("0").domain("vk.ru").path("/").secure().build(),
                Cookie.Builder().name("remixmdevice").value("1920/1080/2/!!-!!!!").domain("vk.ru").path("/").secure().build()
            ))
        }
        override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
            synchronized(values) { values[url.host] = (values[url.host].orEmpty() + cookies).distinctBy { it.name } }
        }
        override fun loadForRequest(url: HttpUrl): List<Cookie> =
            synchronized(values) { values.values.flatten().filter { it.matches(url) } }
    }
    private val http = OkHttpClient.Builder()
        .cookieJar(cookies)
        .callTimeout(45, TimeUnit.SECONDS)
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .followRedirects(true)
        .build()
    private val webAudioHttp = http.newBuilder()
        .followRedirects(false)
        .followSslRedirects(false)
        .build()

    fun isPlaylistLink(raw: String) = parseReference(raw, playlist = true) != null

    fun isTrackLink(raw: String) = parseReference(raw, playlist = false) != null

    /** Detects VK's ordinary playlist-copy URL, which omits the public access key. */
    fun isPlaylistLinkWithoutAccessKey(raw: String): Boolean {
        val candidate = Regex("(?i)(https?://)?(?:www\\.)?(?:vk\\.com|vk\\.ru)/[^\\s]+")
            .find(raw.trim())?.value ?: return false
        return Regex("audio_playlist-?\\d+_\\d+(?:[/_]|$)", RegexOption.IGNORE_CASE)
            .containsMatchIn(candidate)
    }

    fun importPlaylist(raw: String): VkPlaylistImport {
        val ref = parseReference(raw, playlist = true)
            ?: throw IllegalArgumentException("Вставь ссылку на публичный плейлист VK.")
        val entity = "${ref.ownerId}_${ref.itemId}" + (ref.accessKey?.let { "_$it" } ?: "")
        val idsResponse = call("audio.getIdsBySource", mapOf("source" to "playlist", "entity_id" to entity, "ref" to ""))
        val refs = idsResponse.optJSONObject("response")?.optJSONArray("audios") ?: JSONArray()
        if (refs.length() > 5000) throw IllegalStateException("Плейлист VK содержит больше 5000 треков.")
        val ids = buildList {
            for (i in 0 until refs.length()) {
                val id = refs.optJSONObject(i)?.optString("audio_id")?.takeIf { it.matches(Regex("^-?\\d+_\\d+(?:_[A-Za-z0-9]+)?$")) }
                if (id != null) add(id)
            }
        }
        if (ids.isEmpty()) throw IllegalStateException("VK не вернул треки. Проверь, что плейлист открыт и доступен без авторизации.")

        val byKey = linkedMapOf<String, String>()
        ids.forEach { id -> byKey[id.substringBeforeLast('_').let { // preserve optional access key separately
            val parts = id.split("_"); "${parts[0]}_${parts[1]}"
        }] = id }
        val found = linkedMapOf<String, TrackEntity>()
        ids.chunked(50).forEach { batch ->
            val payload = call("audio.getById", mapOf("audios" to batch.joinToString(",")))
            responseItems(payload).forEach { item ->
                val owner = item.optLong("owner_id", 0L)
                val id = item.optLong("id", 0L)
                val key = "${owner}_${id}"
                makeTrack(item, byKey[key])?.let { found[key] = it }
            }
        }
        val ordered = ids.mapNotNull { id ->
            val parts = id.split("_")
            found["${parts[0]}_${parts[1]}"]
        }.distinctBy { it.vkAudioId }
        if (ordered.isEmpty()) throw IllegalStateException("VK вернул список ID, но не предоставил метаданные треков.")
        val titlePayload = runCatching {
            call("audio.getPlaylistById", buildMap {
                put("owner_id", ref.ownerId); put("playlist_id", ref.itemId); put("extended", "1")
                ref.accessKey?.let { put("access_key", it) }
            })
        }.getOrNull()
        val title = titlePayload?.optJSONObject("response")?.optString("title")
            ?.trim()?.takeIf { !it.isNullOrBlank() && it != "null" }
            ?.take(120) ?: "Плейлист VK · ${ref.itemId}"
        val coverUrl = titlePayload?.optJSONObject("response")?.let(::findCover)
        return VkPlaylistImport(title, ref.canonicalPlaylistUrl, coverUrl, ordered)
    }

    private fun postWebAudio(values: Map<String, String>): JSONObject {
        if (!webAudioSessionReady) {
            synchronized(this) {
                if (!webAudioSessionReady) {
                    val boot = Request.Builder().url("https://m.vk.ru/")
                        .header("User-Agent", USER_AGENT)
                        .header("Accept", "text/html")
                        .get().build()
                    webAudioHttp.newCall(boot).execute().use { response ->
                        if (!response.isSuccessful || response.request.url.host != "m.vk.ru") {
                            throw IllegalStateException("VK перенаправил запрос инициализации аудио. Возможно, требуется вход в аккаунт.")
                        }
                    }
                    webAudioSessionReady = true
                }
            }
        }
        val form = FormBody.Builder().apply {
            values.forEach { (key, value) -> add(key, value) }
        }.build()
        val request = Request.Builder()
            .url("https://m.vk.ru/audio")
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/json, text/javascript, */*; q=0.01")
            .header("Referer", "https://m.vk.ru/")
            .header("X-Requested-With", "XMLHttpRequest")
            .post(form)
            .build()
        webAudioHttp.newCall(request).execute().use { response ->
            if (response.code in 300..399 || response.request.url.host != "m.vk.ru") {
                throw IllegalStateException("VK перенаправил запрос списка музыки на страницу авторизации. Анонимный доступ к этому разделу не подтверждён.")
            }
            if (!response.isSuccessful) {
                throw IllegalStateException("VK вернул HTTP ${response.code} при загрузке списка музыки.")
            }
            val body = response.body?.string().orEmpty()
            return runCatching { JSONObject(body) }
                .getOrElse { throw IllegalStateException("VK вернул не JSON при загрузке списка музыки. Возможно, сервер требует авторизацию.") }
        }
    }

    fun importTrack(raw: String): TrackEntity {
        val ref = parseReference(raw, playlist = false)
            ?: throw IllegalArgumentException("Вставь ссылку на отдельный трек VK.")
        val payload = call("audio.getById", mapOf("audios" to ref.audioId))
        val track = responseItems(payload).firstOrNull()?.let { makeTrack(it, ref.audioId) }
            ?: throw IllegalStateException("VK не вернул данные трека. Возможно, он удалён или закрыт.")
        return track.copy(addedManually = true)
    }

    /**
     * Получает свежий URL потока непосредственно перед воспроизведением:
     * VK CDN-ссылки временные, поэтому их нельзя сохранять в Room.
     */
    suspend fun resolveAudioUrl(track: TrackEntity): String = withContext(Dispatchers.IO) {
        val audioId = track.vkAudioId
            ?.takeIf { it.matches(Regex("^-?\\d+_\\d+(?:_[A-Za-z0-9]+){0,2}$")) }
            ?: throw IllegalArgumentException("У трека отсутствует корректный VK ID.")
        val parts = audioId.split("_")
        if (parts.size == 4) {
            val webPayload = postWebAudio(mapOf("act" to "reload_audio", "ids" to audioId))
            val webRow = webPayload.optJSONArray("data")?.optJSONArray(0)?.optJSONArray(0)
            val webUrl = webRow?.optString(2)?.takeIf { isSecureStreamUrl(it) && !it.contains("audio_api_unavailable") }
            if (webUrl != null) return@withContext webUrl
        }
        val apiAudioIds = listOf(parts.take(3).joinToString("_"), parts.take(2).joinToString("_")).distinct()
        val item = apiAudioIds.firstNotNullOfOrNull { candidate ->
            runCatching { responseItems(call("audio.getById", mapOf("audios" to candidate))).firstOrNull() }.getOrNull()
        } ?: throw IllegalStateException("VK не вернул аудиозапись. Возможно, она удалена или недоступна.")
        val streams = item.optJSONArray("audio_streams")
        val candidates = listOf("mp3", "hls_ts")
        for (format in candidates) {
            val url = (0 until (streams?.length() ?: 0))
                .asSequence()
                .mapNotNull { streams?.optJSONObject(it) }
                .firstOrNull { it.optString("type") == format }
                ?.optString("url")
                ?.takeIf { it.isNotBlank() }
                ?: if (format == "mp3") item.optString("url").takeIf { it.startsWith("https://") } else null
            if (url != null && isSecureStreamUrl(url)) return@withContext url
        }
        if (item.has("content_restricted") || item.has("restriction_reason")) {
            throw IllegalStateException("VK ограничил воспроизведение этой композиции.")
        }
        throw IllegalStateException("VK не предоставил поддерживаемый MP3 или HLS-поток для этой композиции.")
    }

    private fun isSecureStreamUrl(raw: String): Boolean {
        val parsed = runCatching { URI(raw) }.getOrNull() ?: return false
        return parsed.scheme.equals("https", ignoreCase = true) &&
            !parsed.host.isNullOrBlank() &&
            parsed.userInfo == null
    }

    private fun ensureAnonymousToken(): String {
        val boot = Request.Builder().url("https://m.vk.ru/").header("User-Agent", USER_AGENT).get().build()
        runCatching { http.newCall(boot).execute().close() }
        val modal = Request.Builder().url("https://vk.ru/al_index.php?act=modals")
            .header("User-Agent", USER_AGENT).header("Referer", "https://m.vk.ru/")
            .header("X-Requested-With", "XMLHttpRequest")
            .post(FormBody.Builder().add("act", "modals").add("al", "1").add("module", "audio").build()).build()
        runCatching { http.newCall(modal).execute().close() }
        val form = FormBody.Builder()
            .add("client_secret", WEB_CLIENT_PARAMETER)
            .add("client_id", CLIENT_ID)
            .add("scopes", "audio_anonymous,video_anonymous,photos_anonymous")
            .add("isApiOauthAnonymEnabled", "false")
            .add("version", "1")
            .add("app_id", CLIENT_ID)
            .build()
        val request = Request.Builder().url("https://login.vk.ru/?act=get_anonym_token")
            .header("User-Agent", USER_AGENT).header("Referer", "https://m.vk.ru/")
            .post(form).build()
        val json = execute(request)
        val data = json.optJSONObject("data")
        val token = data?.optString("access_token")?.takeIf { it.startsWith("anonym.") }
            ?: throw IllegalStateException("VK не выдал анонимный токен. Возможно, публичный доступ временно недоступен.")
        return token
    }

    private var token: String? = null
    private var tokenExpiresAt = 0L
    @Volatile private var webAudioSessionReady = false

    @Synchronized
    private fun call(method: String, values: Map<String, String>): JSONObject {
        val activeToken = token?.takeIf { System.currentTimeMillis() < tokenExpiresAt - 60_000L }
            ?: ensureAnonymousToken().also { token = it; tokenExpiresAt = System.currentTimeMillis() + 3_300_000L }
        val body = FormBody.Builder().apply {
            values.forEach { (key, value) -> add(key, value) }
            add("access_token", activeToken)
        }.build()
        val request = Request.Builder()
            .url("https://web.api.vk.ru/method/$method?v=5.289&client_id=$CLIENT_ID")
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/json")
            .header("Referer", "https://m.vk.ru/")
            .post(body).build()
        val result = execute(request)
        val error = result.optJSONObject("error")
        if (error != null) {
            val code = error.optInt("error_code", -1)
            val detail = error.optString("error_msg").takeIf { it.isNotBlank() && it != "null" }
            val message = when (code) {
                5, 15, 18, 203 -> "VK не разрешил доступ к аудио. Проверь, что плейлист публичный."
                28 -> "VK отклонил авторизацию приложения для метода " + method + ": " + (detail ?: "ключ приложения недоступен") + "."
                else -> "VK API вернул ошибку " + code + " для метода " + method + (detail?.let { ": " + it.take(180) } ?: "") + "."
            }
            throw IllegalStateException(message)
        }
        return result
    }

    private fun execute(request: Request): JSONObject {
        http.newCall(request).execute().use { response ->
            if (!response.isSuccessful) throw IllegalStateException("VK вернул HTTP ${response.code}.")
            val body = response.body?.string().orEmpty()
            return runCatching { JSONObject(body) }
                .getOrElse { throw IllegalStateException("VK вернул ответ неизвестного формата.") }
        }
    }

    private fun responseItems(payload: JSONObject): List<JSONObject> {
        val response = payload.opt("response")
        val array = when (response) {
            is JSONArray -> response
            is JSONObject -> response.optJSONArray("items") ?: response.optJSONArray("audios")
            else -> null
        } ?: return emptyList()
        return buildList { for (i in 0 until array.length()) array.optJSONObject(i)?.let(::add) }
    }

    private fun makeTrack(item: JSONObject, audioId: String?): TrackEntity? {
        val owner = item.optLong("owner_id", 0L)
        val id = item.optLong("id", 0L)
        val artist = item.optString("artist").trim()
        val title = item.optString("title").trim()
        if (owner == 0L || id == 0L || artist.isBlank() || title.isBlank() || artist.equals("null", true) || title.equals("null", true)) return null
        val cover = findCover(item)
        return TrackEntity(
            id = UUID.randomUUID().toString(),
            playlistId = "",
            source = TrackSource.VK,
            artist = artist,
            title = title,
            durationMs = (item.optLong("duration", 0L) * 1000L).coerceAtLeast(0L),
            coverUrl = cover,
            vkAudioId = audioId ?: "${owner}_$id"
        )
    }

    private fun findCover(item: JSONObject): String? {
        val keys = listOf("photo_1200", "photo_1000", "photo_800", "photo_600", "photo_400", "photo_300", "photo_200", "photo_135", "photo_68", "photo_url", "cover_url", "cover_uri")
        for (key in keys) item.optString(key).takeIf { it.startsWith("https://") }?.let { return it }
        val nested = listOf("album", "cover", "thumb", "photo", "image")
        for (key in nested) {
            val value = item.opt(key)
            if (value is JSONObject) {
                for (candidate in keys) value.optString(candidate).takeIf { it.startsWith("https://") }?.let { return it }
                val sizes = value.optJSONArray("sizes")
                if (sizes != null) {
                    for (i in sizes.length() - 1 downTo 0) {
                        sizes.optJSONObject(i)?.optString("url")?.takeIf { it.startsWith("https://") }?.let { return it }
                    }
                }
            }
            if (value is JSONArray) for (i in value.length() - 1 downTo 0) {
                value.optJSONObject(i)?.optString("url")?.takeIf { it.startsWith("https://") }?.let { return it }
            }
        }
        return null
    }

    private fun parseReference(raw: String, playlist: Boolean): VkReference? {
        val candidate = Regex("(?i)(https?://)?(?:www\\.)?(?:vk\\.com|vk\\.ru)/[^\\s]+")
            .find(raw.trim())?.value?.trimEnd('.', ',', ';', ')', ']', '>')
            ?: return null
        val normalized = if (candidate.startsWith("http", true)) candidate else "https://$candidate"
        val uri = runCatching { URI(normalized) }.getOrNull() ?: return null
        val host = uri.host?.lowercase() ?: return null
        if (host !in setOf("vk.com", "www.vk.com", "vk.ru", "www.vk.ru")) return null
        val pathAndQuery = uri.rawPath + (uri.rawQuery?.let { "?$it" } ?: "")
        val patterns = if (playlist) listOf(
            // VK app's "Share via… → Copy" playlist link carries the access key
            // in the audio-<owner>_<playlist>_<key> path.
            Regex("audio(-?\\d+)_(\\d+)_([A-Za-z0-9]{16,})"),
            Regex("playlist/(-?\\d+)_(\\d+)(?:_([A-Za-z0-9]+))?"),
            Regex("audio_playlist(-?\\d+)_(\\d+)(?:[/_]([A-Za-z0-9]+))?")
        ) else listOf(
            Regex("track/(-?\\d+)_(\\d+)(?:_([A-Za-z0-9]+))?"),
            Regex("audio(-?\\d+)_(\\d+)(?:_([A-Za-z0-9]+))?")
        )
        for (pattern in patterns) {
            val match = pattern.find(pathAndQuery) ?: continue
            return VkReference(match.groupValues[1], match.groupValues[2], match.groupValues.getOrNull(3)?.takeIf { it.isNotBlank() })
        }
        val z = Regex("(?:^|[?&])z=audio_playlist(-?\\d+)_(\\d+)(?:/([A-Za-z0-9]+))?").find(pathAndQuery)
        if (playlist && z != null) return VkReference(z.groupValues[1], z.groupValues[2], z.groupValues.getOrNull(3)?.takeIf { it.isNotBlank() })
        return null
    }

    companion object {
        private const val CLIENT_ID = "6287487"
        private const val WEB_CLIENT_PARAMETER = "QbYic1K3lEV5kTGiqlq2"
        private const val USER_AGENT = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
    }
}
