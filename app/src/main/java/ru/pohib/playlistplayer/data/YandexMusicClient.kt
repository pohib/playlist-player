package ru.pohib.playlistplayer.data

import android.content.Context
import android.util.Xml
import okhttp3.FormBody
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONArray
import org.json.JSONObject
import java.net.URI
import java.util.UUID
import java.security.MessageDigest
import org.xmlpull.v1.XmlPullParser
import java.util.concurrent.TimeUnit

data class YandexAccountPlaylist(val id: String, val title: String, val url: String, val trackCount: Int, val coverUrl: String?)

data class YandexPlaylistImport(
    val title: String,
    val sourceUrl: String,
    val tracks: List<TrackEntity>
)

/**
 * Imports public Yandex Music playlists without requiring an account token.
 * The API host is fixed; user-provided URLs are parsed only for playlist identifiers.
 */
class YandexMusicClient(private val context: Context? = null) {
    private val http = OkHttpClient.Builder()
        .callTimeout(45, TimeUnit.SECONDS)
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .build()

    fun isPlaylistLink(rawUrl: String): Boolean = parsePlaylistUrl(rawUrl) != null
    fun isTrackLink(rawUrl: String): Boolean = parseTrackUrl(rawUrl) != null

    fun importTrack(rawUrl: String): TrackEntity {
        val ref = parseTrackUrl(rawUrl)
            ?: throw IllegalArgumentException("Вставь ссылку на трек Яндекс Музыки.")
        val lookup = ref.albumId?.let { "${ref.trackId}:$it" } ?: ref.trackId
        val tracks = postTracks(lookup).optJSONArray("result") ?: JSONArray()
        val track = tracks.optJSONObject(0)
            ?: throw IllegalStateException("Яндекс Музыка не вернула данные трека.")
        val title = track.optString("title").trim()
        if (title.isBlank() || title == "null") throw IllegalStateException("У трека нет названия.")
        val artists = track.optJSONArray("artists")
        val artistNames = buildList {
            if (artists != null) for (index in 0 until artists.length()) {
                val name = artists.optJSONObject(index)?.optString("name")?.trim()
                if (!name.isNullOrBlank() && name != "null") add(name)
            }
        }
        val albums = track.optJSONArray("albums")
        val albumId = albums?.optJSONObject(0)?.optString("id")?.takeIf { it.isNotBlank() && it != "null" }
            ?: ref.albumId
        val cover = track.optString("coverUri").takeIf { it.isNotBlank() && it != "null" }
            ?: albums?.optJSONObject(0)?.optString("coverUri")?.takeIf { it.isNotBlank() && it != "null" }
        val coverUrl = cover?.replace("%%", "400x400")?.let { if (it.startsWith("http")) it else "https://$it" }
        return TrackEntity(
            id = UUID.randomUUID().toString(),
            playlistId = "",
            source = TrackSource.YANDEX,
            artist = artistNames.ifEmpty { listOf("Неизвестный исполнитель") }.joinToString(", "),
            title = title,
            durationMs = track.optLong("durationMs", 0L).coerceAtLeast(0L),
            coverUrl = coverUrl,
            yandexId = ref.trackId,
            yandexUrl = albumId?.let { "https://music.yandex.ru/album/$it/track/${ref.trackId}" }
                ?: "https://music.yandex.ru/track/${ref.trackId}",
            addedManually = true
        )
    }

    fun importPublicPlaylist(rawUrl: String): YandexPlaylistImport {
        val ref = parsePlaylistUrl(rawUrl)
            ?: throw IllegalArgumentException("Вставь ссылку на публичный плейлист Яндекс Музыки.")
        val endpoint = when (ref.kind) {
            "user" -> "/users/${ref.owner}/playlists/${ref.playlistId}"
            else -> "/playlist/${ref.playlistId}"
        }
        val payload = get(endpoint)
        val result = payload.optJSONObject("result")
            ?: throw IllegalStateException("Яндекс Музыка вернула ответ без данных плейлиста.")
        val rawTracks = result.optJSONArray("tracks") ?: JSONArray()
        val fullById = linkedMapOf<String, JSONObject>()
        val missing = mutableListOf<String>()

        for (index in 0 until rawTracks.length()) {
            val item = rawTracks.optJSONObject(index) ?: continue
            val embedded = item.optJSONObject("track")
            val id = (embedded?.optString("id")?.takeIf { it.isNotBlank() && it != "null" }
                ?: item.optString("id").takeIf { it.isNotBlank() && it != "null" })
                ?: continue
            if (embedded != null) fullById[id] = embedded
            else {
                val albumId = item.optString("albumId").takeIf { it.isNotBlank() && it != "null" }
                missing += if (albumId == null) id else "$id:$albumId"
            }
        }

        missing.distinct().chunked(100).forEach { batch ->
            val tracksPayload = postTracks(batch.joinToString(","))
            val arr = tracksPayload.optJSONArray("result") ?: JSONArray()
            for (index in 0 until arr.length()) {
                val track = arr.optJSONObject(index) ?: continue
                val id = track.optString("id")
                if (id.isNotBlank() && id != "null") fullById[id] = track
            }
        }

        val imported = mutableListOf<TrackEntity>()
        for (index in 0 until rawTracks.length()) {
            val item = rawTracks.optJSONObject(index) ?: continue
            val embedded = item.optJSONObject("track")
            val id = embedded?.optString("id")?.takeIf { it.isNotBlank() && it != "null" }
                ?: item.optString("id").takeIf { it.isNotBlank() && it != "null" }
                ?: continue
            val track = fullById[id] ?: continue
            val title = track.optString("title").trim()
            if (title.isBlank() || title == "null") continue
            val artists = track.optJSONArray("artists")
            val artistNames = buildList {
                if (artists != null) for (artistIndex in 0 until artists.length()) {
                    val name = artists.optJSONObject(artistIndex)?.optString("name")?.trim()
                    if (!name.isNullOrBlank() && name != "null") add(name)
                }
            }
            val albums = track.optJSONArray("albums")
            val albumId = albums?.optJSONObject(0)?.optString("id")?.takeIf { !it.isNullOrBlank() && it != "null" }
            val cover = track.optString("coverUri").takeIf { it.isNotBlank() && it != "null" }
                ?: albums?.optJSONObject(0)?.optString("coverUri")?.takeIf { it.isNotBlank() && it != "null" }
            val coverUrl = cover?.replace("%%", "400x400")?.let {
                if (it.startsWith("http")) it else "https://$it"
            }
            imported += TrackEntity(
                id = UUID.randomUUID().toString(),
                playlistId = "",
                source = TrackSource.YANDEX,
                artist = artistNames.ifEmpty { listOf("Неизвестный исполнитель") }.joinToString(", "),
                title = title,
                durationMs = track.optLong("durationMs", 0L).coerceAtLeast(0L),
                coverUrl = coverUrl,
                yandexId = id,
                yandexUrl = albumId?.let { "https://music.yandex.ru/album/$it/track/$id" }
                    ?: "https://music.yandex.ru/track/$id",
                sortOrder = index
            )
        }
        if (imported.isEmpty()) {
            throw IllegalStateException("В плейлисте не найдены доступные треки. Возможно, он пуст или закрыт.")
        }
        val title = result.optString("title").trim().ifBlank { "Плейлист Яндекс Музыки" }
        return YandexPlaylistImport(title, ref.canonicalUrl, imported)
    }

    suspend fun resolveAudioUrl(track: TrackEntity): String = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
        val id = track.yandexId?.takeIf { it.isNotBlank() }
            ?: throw IllegalArgumentException("У трека нет ID Яндекс Музыки.")
        val variants = get("/tracks/$id/download-info").optJSONArray("result") ?: JSONArray()
        var best: JSONObject? = null
        for (index in 0 until variants.length()) {
            val item = variants.optJSONObject(index) ?: continue
            if (item.optBoolean("preview", false)) continue
            if (!item.optString("codec").equals("mp3", ignoreCase = true)) continue
            if (best == null || item.optInt("bitrateInKbps") > best!!.optInt("bitrateInKbps")) best = item
        }
        val infoUrl = best?.optString("downloadInfoUrl")?.takeIf { it.isNotBlank() }
            ?: throw IllegalStateException("Яндекс не предоставил полный аудиопоток. Проверь подписку и доступ к треку.")
        val request = Request.Builder().url(infoUrl)
            .header("User-Agent", "Yandex-Music-API")
            .get().build()
        http.newCall(request).execute().use { response ->
            if (!response.isSuccessful) throw IllegalStateException("Не удалось получить аудиопоток Яндекс Музыки (HTTP ${response.code}).")
            val parser = Xml.newPullParser()
            val stream = response.body?.byteStream()
                ?: throw IllegalStateException("Яндекс вернул пустой ответ аудиопотока.")
            parser.setInput(stream, "UTF-8")
            var host: String? = null
            var path: String? = null
            var ts: String? = null
            var salt: String? = null
            var event = parser.eventType
            while (event != XmlPullParser.END_DOCUMENT) {
                if (event == XmlPullParser.START_TAG) {
                    when (parser.name) {
                        "host" -> host = parser.nextText()
                        "path" -> path = parser.nextText()
                        "ts" -> ts = parser.nextText()
                        "s" -> salt = parser.nextText()
                    }
                }
                event = parser.next()
            }
            val safeHost = host?.takeIf { it.isNotBlank() } ?: throw IllegalStateException("Яндекс вернул некорректный адрес аудио.")
            val safePath = path?.takeIf { it.startsWith("/") } ?: throw IllegalStateException("Яндекс вернул некорректный путь аудио.")
            val safeTs = ts?.takeIf { it.isNotBlank() } ?: throw IllegalStateException("Яндекс не вернул временную метку потока.")
            val safeSalt = salt?.takeIf { it.isNotBlank() } ?: throw IllegalStateException("Яндекс не вернул подпись потока.")
            val input = "XGRlBW9FXlekgbPrRHuSi" + safePath.drop(1) + safeSalt
            val signature = MessageDigest.getInstance("MD5")
                .digest(input.toByteArray(Charsets.UTF_8))
                .joinToString("") { "%02x".format(it) }
            "https://$safeHost/get-mp3/$signature/$safeTs$safePath"
        }
    }

    fun fetchAccountPlaylists(): List<YandexAccountPlaylist> {
        val status = get("/account/status").optJSONObject("result")
            ?: throw IllegalStateException("Не удалось получить состояние аккаунта Яндекс Музыки.")
        val account = status.optJSONObject("account")
            ?: throw IllegalStateException("Яндекс не вернул данные аккаунта.")
        val uid = account.optString("uid").takeIf { it.isNotBlank() && it != "null" }
            ?: throw IllegalStateException("Не удалось определить ID аккаунта Яндекс Музыки.")
        val raw = get("/users/$uid/playlists/list").optJSONArray("result") ?: JSONArray()
        val playlists = buildList {
            for (index in 0 until raw.length()) {
                val item = raw.optJSONObject(index) ?: continue
                val kind = item.optString("kind").takeIf { it.isNotBlank() && it != "null" } ?: continue
                val owner = item.optString("uid").takeIf { it.isNotBlank() && it != "null" } ?: uid
                val cover = item.optJSONObject("cover")?.optString("uri")
                    ?: item.optString("coverUri").takeIf { it.isNotBlank() && it != "null" }
                add(
                    YandexAccountPlaylist(
                        id = "$owner:$kind",
                        title = item.optString("title").ifBlank { "Плейлист" },
                        url = "https://music.yandex.ru/users/$owner/playlists/$kind",
                        trackCount = item.optInt("trackCount", 0).coerceAtLeast(0),
                        coverUrl = cover?.replace("%%", "400x400")?.let { if (it.startsWith("http")) it else "https://$it" }
                    )
                )
            }
        }

        // «Мне нравится» не во всех ответах /playlists/list присутствует как обычный плейлист.
        // В настольной и iOS-версиях он добавляется отдельно через likes/tracks.
        val likedCount = if (playlists.any { it.id == "$uid:3" }) {
            null
        } else {
            runCatching {
                get("/users/$uid/likes/tracks")
                    .optJSONObject("result")
                    ?.optJSONObject("library")
                    ?.optJSONArray("tracks")
                    ?.length() ?: 0
            }.getOrDefault(0)
        }
        return appendYandexLikedPlaylist(uid, playlists, likedCount)
    }

    private fun get(path: String): JSONObject = execute(
        Request.Builder().url("https://api.music.yandex.net$path")
            .header("User-Agent", "Yandex-Music-API")
            .header("X-Yandex-Music-Client", "YandexMusicAndroid/24023231")
            .get().build()
    )

    private fun postTracks(ids: String): JSONObject {
        val body = FormBody.Builder().add("track-ids", ids).build()
        return execute(
            Request.Builder().url("https://api.music.yandex.net/tracks")
                .header("User-Agent", "Yandex-Music-API")
                .header("X-Yandex-Music-Client", "YandexMusicAndroid/24023231")
                .post(body).build()
        )
    }

    private fun execute(request: Request): JSONObject {
        context?.let { YandexOAuthClient().refreshIfNeeded(it) }
        val token = context?.let(YandexTokenStore::read)?.accessToken
        val authenticated = request.newBuilder()
            .apply { if (!token.isNullOrBlank()) header("Authorization", "OAuth $token") }
            .build()
        http.newCall(authenticated).execute().use { response ->
            if (!response.isSuccessful) {
                val message = when (response.code) {
                    401, 403 -> "Яндекс не разрешил доступ. Проверь, что плейлист публичный."
                    404 -> "Плейлист не найден. Проверь ссылку."
                    else -> "Яндекс Музыка вернула ошибку HTTP ${response.code}."
                }
                throw IllegalStateException(message)
            }
            val body = response.body?.string().orEmpty()
            val json = runCatching { JSONObject(body) }
                .getOrElse { throw IllegalStateException("Яндекс Музыка вернула некорректный ответ.") }
            if (json.optString("error").isNotBlank() || json.has("error")) {
                throw IllegalStateException("Яндекс Музыка отклонила запрос. Проверь доступность плейлиста.")
            }
            return json
        }
    }

    private data class PlaylistRef(
        val kind: String,
        val owner: String,
        val playlistId: String,
        val canonicalUrl: String
    )

    private data class TrackRef(val trackId: String, val albumId: String?)

    private fun parseTrackUrl(raw: String): TrackRef? {
        val candidate = Regex("(?i)(https?://)?music\\.yandex\\.[a-z]{2,}/[^\\s]+")
            .find(raw.trim())?.value?.trimEnd('.', ',', ';', ')', ']', '>')
            ?: return null
        val normalized = if (candidate.startsWith("http", true)) candidate else "https://$candidate"
        val uri = runCatching { URI(normalized) }.getOrNull() ?: return null
        val host = uri.host?.lowercase() ?: return null
        if (!host.matches(Regex("music\\.yandex\\.[a-z]{2,}"))) return null
        val parts = uri.path.split('/').filter { it.isNotBlank() }
        if (parts.size >= 4 && parts[0] == "album" && parts[2] == "track" && parts[3].matches(Regex("\\d+"))) {
            return TrackRef(parts[3], parts[1].takeIf { it.matches(Regex("\\d+")) })
        }
        if (parts.size >= 2 && parts[0] == "track" && parts[1].matches(Regex("\\d+"))) {
            return TrackRef(parts[1], null)
        }
        return null
    }

    private fun parsePlaylistUrl(raw: String): PlaylistRef? {
        val candidate = Regex("(?i)(https?://)?music\\.yandex\\.[a-z]{2,}/[^\\s]+")
            .find(raw.trim())?.value?.trimEnd('.', ',', ';', ')', ']', '>')
            ?: return null
        val normalized = if (candidate.startsWith("http", true)) candidate else "https://$candidate"
        val uri = runCatching { URI(normalized) }.getOrNull() ?: return null
        val host = uri.host?.lowercase() ?: return null
        if (!host.matches(Regex("music\\.yandex\\.[a-z]{2,}"))) return null
        val parts = uri.path.split('/').filter { it.isNotBlank() }
        if (parts.size >= 4 && parts[0] == "users" && parts[2] == "playlists" && parts[3].matches(Regex("\\d+"))) {
            val owner = parts[1]
            val id = parts[3]
            return PlaylistRef("user", owner, id, "https://music.yandex.ru/users/$owner/playlists/$id")
        }
        if (parts.size >= 2 && parts[0] == "playlists" &&
            parts[1].matches(Regex("[0-9a-fA-F-]{20,}"))) {
            val id = parts[1]
            return PlaylistRef("uuid", "", id, "https://music.yandex.ru/playlists/$id")
        }
        return null
    }
}

/** Mirrors the desktop/iOS fallback for accounts where likes are omitted from playlists/list. */
internal fun appendYandexLikedPlaylist(
    uid: String,
    playlists: List<YandexAccountPlaylist>,
    likedTrackCount: Int?
): List<YandexAccountPlaylist> {
    val result = playlists.toMutableList()
    if (result.none { it.id == "$uid:3" }) {
        result += YandexAccountPlaylist(
            id = "$uid:3",
            title = "Мне нравится",
            url = "https://music.yandex.ru/users/$uid/playlists/3",
            trackCount = (likedTrackCount ?: 0).coerceAtLeast(0),
            coverUrl = null
        )
    }
    return result.sortedBy { it.title.lowercase(java.util.Locale.ROOT) }
}
