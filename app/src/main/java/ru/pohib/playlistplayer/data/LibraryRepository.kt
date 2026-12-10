package ru.pohib.playlistplayer.data

import android.content.Context
import android.media.MediaMetadataRetriever
import android.net.Uri
import androidx.documentfile.provider.DocumentFile
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import kotlin.coroutines.coroutineContext
import java.io.File
import okhttp3.OkHttpClient
import okhttp3.Request
import java.util.UUID

data class ImportResult(val playlists: Int, val tracks: Int, val failures: List<String>)

class LibraryRepository(private val context: Context, private val dao: PlaylistDao) {

    data class OfflineBatchResult(val downloaded: Int, val failures: List<String>)

    suspend fun downloadPlaylistOffline(
        playlistId: String,
        onProgress: (Int, Int, String) -> Unit = { _, _, _ -> }
    ): OfflineBatchResult = withContext(Dispatchers.IO) {
        val pending = dao.getTracks(playlistId).filter {
            it.source != TrackSource.LOCAL && !it.offlineDownload && it.localUri.isNullOrBlank()
        }
        var downloaded = 0
        val failures = mutableListOf<String>()
        pending.forEachIndexed { index, track ->
            coroutineContext.ensureActive()
            try {
                downloadOffline(track)
                downloaded++
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                failures += "${track.title}: ${error.message ?: "ошибка загрузки"}"
            }
            onProgress(index + 1, pending.size, track.title)
        }
        OfflineBatchResult(downloaded, failures)
    }

    suspend fun deletePlaylist(playlistId: String) = withContext(Dispatchers.IO) {
        dao.getTracks(playlistId).forEach { track ->
            removeManagedAudio(track)
            dao.deleteTrack(track.id)
        }
        dao.deletePlaylist(playlistId)
    }

    suspend fun deleteTrack(trackId: String) = withContext(Dispatchers.IO) {
        val track = dao.getTrack(trackId) ?: return@withContext
        removeManagedAudio(track)
        dao.deleteTrack(trackId)
    }

    suspend fun downloadOffline(track: TrackEntity, onProgress: (Long, Long) -> Unit = { _, _ -> }) = withContext(Dispatchers.IO) {
        require(track.source != TrackSource.LOCAL && track.localUri.isNullOrBlank()) {
            "Для этого трека уже выбран локальный аудиофайл."
        }
        val url = when {
            !track.vkAudioId.isNullOrBlank() -> VkClient().resolveAudioUrl(track)
            track.source == TrackSource.VK -> VkClient().resolveAudioUrl(track)
            track.source == TrackSource.YANDEX -> YandexMusicClient(context).resolveAudioUrl(track)
            else -> error("Для этого источника офлайн-загрузка не поддерживается.")
        }
        val uri = Uri.parse(url)
        require(uri.scheme == "https" && !uri.host.isNullOrBlank()) { "Источник вернул небезопасную ссылку." }
        require(!url.contains(".m3u8", ignoreCase = true) && !url.contains("hls", ignoreCase = true)) {
            "Источник предоставляет только HLS-поток. Офлайн-сохранение этого формата пока не поддерживается."
        }
        val directory = File(context.filesDir, "offline").apply { mkdirs() }
        val extension = when {
            url.substringBefore('?').endsWith(".m4a", true) -> "m4a"
            url.substringBefore('?').endsWith(".aac", true) -> "aac"
            else -> "mp3"
        }
        val destination = File(directory, "${track.id}.$extension")
        val temporary = File(directory, "${track.id}.$extension.part")
        try {
            val request = Request.Builder().url(url)
                .header("User-Agent", "PlaylistPlayer-Android")
                .get().build()
            OkHttpClient().newCall(request).execute().use { response ->
                if (!response.isSuccessful) throw IllegalStateException("Не удалось скачать трек (HTTP ${response.code}).")
                val body = response.body ?: throw IllegalStateException("Источник вернул пустой аудиофайл.")
                val contentType = body.contentType()?.toString().orEmpty()
                require(!contentType.contains("mpegurl", true) && !contentType.contains("text/", true)) {
                    "Источник вернул плейлист или текст вместо аудиофайла."
                }
                val total = body.contentLength().coerceAtLeast(0L)
                body.byteStream().use { input ->
                    temporary.outputStream().buffered().use { output ->
                        val buffer = ByteArray(64 * 1024)
                        var received = 0L
                        while (true) {
                            coroutineContext.ensureActive()
                            val count = input.read(buffer)
                            if (count < 0) break
                            output.write(buffer, 0, count)
                            received += count
                            onProgress(received, total)
                        }
                    }
                }
                if (temporary.length() < 1024L) throw IllegalStateException("Полученный файл слишком мал или пуст.")
            }
            val retriever = android.media.MediaMetadataRetriever()
            try {
                retriever.setDataSource(temporary.absolutePath)
                require(retriever.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_DURATION) != null) {
                    "Скачанный файл не распознан как аудио."
                }
            } finally {
                retriever.release()
            }
            if (destination.exists()) destination.delete()
            check(temporary.renameTo(destination)) { "Не удалось сохранить аудиофайл." }
            val downloadedCover = track.coverPath ?: track.coverUrl?.let { coverUrl ->
                runCatching { downloadCover(coverUrl, File(directory, "${track.id}-cover")) }.getOrNull()
            }
            val updated = track.copy(
                localUri = Uri.fromFile(destination).toString(),
                localFilename = destination.name,
                coverPath = downloadedCover ?: track.coverPath,
                offlineDownload = true
            )
            dao.upsertTracks(listOf(updated))
            updated
        } catch (error: Throwable) {
            temporary.delete()
            throw error
        }
    }

    private fun downloadCover(url: String, destinationBase: File): String? {
        val uri = Uri.parse(url)
        require(uri.scheme == "https" && !uri.host.isNullOrBlank()) { "Некорректная ссылка на обложку." }
        val request = Request.Builder().url(url)
            .header("User-Agent", "PlaylistPlayer-Android")
            .get().build()
        OkHttpClient().newCall(request).execute().use { response ->
            if (!response.isSuccessful) throw IllegalStateException("Не удалось скачать обложку (HTTP ${response.code}).")
            val body = response.body ?: throw IllegalStateException("Источник вернул пустую обложку.")
            val extension = when (body.contentType()?.subtype?.lowercase()) {
                "jpeg", "jpg" -> "jpg"
                "png" -> "png"
                "webp" -> "webp"
                "avif" -> "avif"
                else -> throw IllegalStateException("Источник не вернул изображение обложки.")
            }
            if (body.contentLength() > 12L * 1024 * 1024) throw IllegalStateException("Обложка слишком большая.")
            val destination = File(destinationBase.parentFile, "${destinationBase.name}.$extension")
            val temporary = File(destination.parentFile, destination.name + ".part")
            body.byteStream().use { input ->
                temporary.outputStream().buffered().use { output ->
                    val buffer = ByteArray(16 * 1024)
                    var total = 0L
                    while (true) {
                        val count = input.read(buffer)
                        if (count < 0) break
                        total += count
                        if (total > 12L * 1024 * 1024) throw IllegalStateException("Обложка слишком большая.")
                        output.write(buffer, 0, count)
                    }
                }
            }
            if (temporary.length() == 0L) { temporary.delete(); throw IllegalStateException("Обложка пустая.") }
            if (destination.exists()) destination.delete()
            check(temporary.renameTo(destination)) { "Не удалось сохранить обложку." }
            return destination.absolutePath
        }
    }

    suspend fun removeOffline(track: TrackEntity) = withContext(Dispatchers.IO) {
        if (!track.offlineDownload) return@withContext
        track.localFilename?.let { filename ->
            if (dao.countTracksUsingLocalFilename(filename, track.id) == 0) {
                File(File(context.filesDir, "offline"), filename).delete()
            }
        }
        dao.upsertTracks(listOf(track.copy(localUri = null, localFilename = null, offlineDownload = false)))
    }

    suspend fun offlineStorageUsageBytes(): Long = withContext(Dispatchers.IO) {
        val directory = File(context.filesDir, "offline")
        if (!directory.exists()) 0L
        else directory.walkTopDown().filter { it.isFile }.sumOf { it.length() }
    }

    suspend fun clearPlaylistOfflineDownloads(playlistId: String): Int = withContext(Dispatchers.IO) {
        val tracks = dao.getTracks(playlistId).filter { it.offlineDownload }
        if (tracks.isNotEmpty()) {
            dao.upsertTracks(tracks.map {
                it.copy(localUri = null, localFilename = null, offlineDownload = false)
            })
        }
        // Keep any managed file still referenced by another playlist or favorite.
        val referencedFilenames = dao.getAllTracks().mapNotNull { it.localFilename }.toSet()
        File(context.filesDir, "offline").listFiles()
            ?.filter { it.isFile && it.name !in referencedFilenames }
            ?.forEach { it.delete() }
        tracks.size
    }

    suspend fun clearOfflineDownloads(): Int = withContext(Dispatchers.IO) {
        val tracks = dao.getOfflineTracks()
        if (tracks.isNotEmpty()) {
            dao.upsertTracks(tracks.map {
                it.copy(localUri = null, localFilename = null, offlineDownload = false)
            })
        }

        // Other library entries may intentionally reference the same managed file.
        // Delete only files that are no longer referenced after offline links are cleared.
        val referencedFilenames = dao.getAllTracks().mapNotNull { it.localFilename }.toSet()
        File(context.filesDir, "offline").listFiles()
            ?.filter { it.isFile && it.name !in referencedFilenames }
            ?.forEach { it.delete() }
        tracks.size
    }
    private val audioExtensions = setOf("mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "aiff", "aif")

    suspend fun importAppleMusicLink(url: String, developerToken: String): ImportResult = withContext(Dispatchers.IO) {
        val imported = AppleMusicClient(developerToken).importLink(url).getOrThrow()
        when (imported) {
            is AppleMusicPlaylistImport -> mergeAppleMusicPlaylist(imported)
            is TrackEntity -> {
                val id = imported.appleMusicId.orEmpty()
                if (id.isBlank()) return@withContext ImportResult(0, 0, listOf("Apple Music не вернул ID трека."))
                if (dao.findTrackByAppleMusicId(id) != null) {
                    ImportResult(0, 0, listOf("Этот трек Apple Music уже есть в библиотеке."))
                } else {
                    val playlist = dao.findSinglesBucket() ?: PlaylistEntity(
                        id = UUID.randomUUID().toString(),
                        title = "Отдельные треки",
                        isSinglesBucket = true,
                        sortOrder = Int.MAX_VALUE
                    ).also { dao.upsertPlaylist(it) }
                    val current = dao.getTracks(playlist.id)
                    dao.upsertTracks(listOf(imported.copy(
                        playlistId = playlist.id,
                        sortOrder = (current.maxOfOrNull { it.sortOrder } ?: -1) + 1
                    )))
                    ImportResult(1, 1, emptyList())
                }
            }
            else -> ImportResult(0, 0, listOf("Apple Music вернул неподдерживаемый тип записи."))
        }
    }

    private suspend fun mergeAppleMusicPlaylist(imported: AppleMusicPlaylistImport): ImportResult {
        val existing = dao.findPlaylistBySourceUrl(imported.url)
            ?: dao.getPlaylistByAppleMusicId("%/playlist/%/${imported.id}")
        val playlistId = existing?.id ?: UUID.randomUUID().toString()
        val playlist = PlaylistEntity(
            id = playlistId,
            title = existing?.title?.takeIf { it.isNotBlank() } ?: imported.title,
            sourceUrl = imported.url,
            lastSyncedAt = System.currentTimeMillis(),
            removeMissingOnSync = existing?.removeMissingOnSync ?: false,
            customCoverPath = existing?.customCoverPath,
            isSinglesBucket = false,
            sortOrder = existing?.sortOrder ?: 0,
            isPinned = existing?.isPinned ?: false
        )
        val previous = existing?.let { dao.getTracks(playlistId) }.orEmpty()
        val previousById = previous.filter { it.appleMusicId != null }.associateBy { it.appleMusicId }
        var nextOrder = (previous.maxOfOrNull { it.sortOrder } ?: -1) + 1
        val remoteIds = imported.tracks.mapNotNull { it.appleMusicId }.toSet()
        val merged = imported.tracks.map { remote ->
            val old = remote.appleMusicId?.let(previousById::get)
            mergeSyncedTrack(remote, old, playlistId, nextOrder++)
        }
        val retained = previous.filter { old ->
            old.appleMusicId == null || old.addedManually ||
                (!playlist.removeMissingOnSync && old.appleMusicId !in remoteIds)
        }
        replaceSyncedPlaylist(playlist, previous, (merged + retained).distinctBy { it.id })
        return ImportResult(1, merged.count { it.appleMusicId !in previousById }, emptyList())
    }

    suspend fun importYandexLink(url: String): ImportResult = withContext(Dispatchers.IO) {
        val client = YandexMusicClient(context)
        when {
            client.isPlaylistLink(url) -> importYandexPlaylist(url)
            client.isTrackLink(url) -> {
                val track = client.importTrack(url)
                val existing = dao.findTrackByYandexId(track.yandexId.orEmpty())
                if (existing != null) {
                    ImportResult(0, 0, listOf("Этот трек уже есть в библиотеке."))
                } else {
                    val playlist = dao.findSinglesBucket() ?: PlaylistEntity(
                        id = UUID.randomUUID().toString(),
                        title = "Отдельные треки",
                        isSinglesBucket = true,
                        sortOrder = Int.MAX_VALUE
                    ).also { dao.upsertPlaylist(it) }
                    val current = dao.getTracks(playlist.id)
                    dao.upsertTracks(listOf(track.copy(
                        playlistId = playlist.id,
                        sortOrder = (current.maxOfOrNull { it.sortOrder } ?: -1) + 1
                    )))
                    ImportResult(1, 1, emptyList())
                }
            }
            else -> throw IllegalArgumentException("Ссылка должна вести на публичный плейлист или трек Яндекс Музыки.")
        }
    }


    suspend fun importSpotifyAccount(clientId: String): ImportResult = withContext(Dispatchers.IO) {
        val api = SpotifyApiClient(context, clientId)
        val failures = mutableListOf<String>()
        var playlistCount = 0
        var trackCount = 0
        val remotePlaylists = api.fetchUserPlaylists()
        remotePlaylists.forEach { remote ->
            coroutineContext.ensureActive()
            try {
                val importedTracks = api.fetchPlaylistTracks(remote.id)
                // Do not apply a destructive "remove missing" sync when Spotify returned
                // fewer usable entries than the playlist metadata reports. Hidden,
                // unavailable or local-only items must not erase previously imported data.
                if (importedTracks.size < remote.trackCount) {
                    failures += "${remote.name}: получено ${importedTracks.size} из ${remote.trackCount} треков; синхронизация пропущена, чтобы не удалять недоступные записи."
                    return@forEach
                }
                val result = mergeSpotifyPlaylist(
                    id = "spotify-playlist:${remote.id}",
                    title = remote.name,
                    sourceUrl = "spotify:playlist:${remote.id}",
                    remoteTracks = importedTracks
                )
                playlistCount += result.playlists
                trackCount += result.tracks
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                failures += "${remote.name}: ${error.message ?: "ошибка импорта"}"
            }
        }
        coroutineContext.ensureActive()
        try {
            val saved = api.fetchSavedTracks()
            val result = mergeSpotifyPlaylist(
                id = "spotify-saved-tracks",
                title = "Сохранённые в Spotify",
                sourceUrl = "spotify:saved-tracks",
                remoteTracks = saved
            )
            playlistCount += result.playlists
            trackCount += result.tracks
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (error: Exception) {
            failures += "Сохранённые треки: ${error.message ?: "ошибка импорта"}"
        }
        ImportResult(playlistCount, trackCount, failures.take(8))
    }

    private suspend fun mergeSpotifyPlaylist(
        id: String,
        title: String,
        sourceUrl: String,
        remoteTracks: List<SpotifyTrackSummary>
    ): ImportResult {
        val existing = dao.getPlaylist(id)
        val playlist = PlaylistEntity(
            id = id,
            title = title,
            sourceUrl = sourceUrl,
            lastSyncedAt = System.currentTimeMillis(),
            removeMissingOnSync = existing?.removeMissingOnSync ?: false,
            customCoverPath = existing?.customCoverPath,
            isSinglesBucket = false,
            sortOrder = existing?.sortOrder ?: 0,
            isPinned = existing?.isPinned ?: false
        )
        val previous = existing?.let { dao.getTracks(id) }.orEmpty()
        val previousById = previous.filter { it.spotifyId != null }.associateBy { it.spotifyId }
        var nextOrder = (previous.maxOfOrNull { it.sortOrder } ?: -1) + 1
        val remoteIds = remoteTracks.map { it.id }.toSet()
        val merged = remoteTracks.map { remote ->
            val old = previousById[remote.id]
            val mapped = TrackEntity(
                id = old?.id ?: "$id:${remote.id}",
                playlistId = id,
                source = TrackSource.SPOTIFY,
                artist = remote.artist,
                title = remote.title,
                durationMs = remote.durationMs,
                coverUrl = remote.coverUrl,
                spotifyId = remote.id,
                sortOrder = old?.sortOrder ?: nextOrder++
            )
            mergeSyncedTrack(mapped, old, id, mapped.sortOrder)
        }
        val retained = previous.filter { old ->
            old.spotifyId == null || old.addedManually ||
                (!playlist.removeMissingOnSync && old.spotifyId !in remoteIds)
        }
        replaceSyncedPlaylist(playlist, previous, (merged + retained).distinctBy { it.id })
        return ImportResult(1, merged.count { it.spotifyId !in previousById }, emptyList())
    }

    suspend fun importYandexAccountPlaylists(): ImportResult = withContext(Dispatchers.IO) {
        val remote = YandexMusicClient(context).fetchAccountPlaylists()
        var playlistCount = 0
        var trackCount = 0
        val failures = mutableListOf<String>()
        remote.forEach { item ->
            runCatching { importYandexPlaylist(item.url) }
                .onSuccess { result -> playlistCount += result.playlists; trackCount += result.tracks }
                .onFailure { error -> failures += "${item.title}: ${error.message ?: "ошибка импорта"}" }
        }
        ImportResult(playlistCount, trackCount, failures.take(5))
    }

    suspend fun importYandexPlaylist(url: String): ImportResult = withContext(Dispatchers.IO) {
        val imported = YandexMusicClient(context).importPublicPlaylist(url)
        val existing = dao.findPlaylistBySourceUrl(imported.sourceUrl)
        val playlistId = existing?.id ?: UUID.randomUUID().toString()
        val playlist = PlaylistEntity(
            id = playlistId,
            title = existing?.title?.takeIf { it.isNotBlank() } ?: imported.title,
            sourceUrl = imported.sourceUrl,
            lastSyncedAt = System.currentTimeMillis(),
            removeMissingOnSync = existing?.removeMissingOnSync ?: false,
            customCoverPath = existing?.customCoverPath,
            isSinglesBucket = false,
            sortOrder = existing?.sortOrder ?: 0,
            isPinned = existing?.isPinned ?: false
        )
        val previousTracks = existing?.let { dao.getTracks(playlistId) }.orEmpty()
        val previousByYandexId = previousTracks.filter { it.yandexId != null }.associateBy { it.yandexId }
        var nextOrder = (previousTracks.maxOfOrNull { it.sortOrder } ?: -1) + 1
        val remoteIds = imported.tracks.mapNotNull { it.yandexId }.toSet()
        val mergedRemote = imported.tracks.map { remote ->
            val previous = remote.yandexId?.let(previousByYandexId::get)
            mergeSyncedTrack(
                remote,
                previous,
                playlistId,
                if (previous == null) nextOrder++ else previous.sortOrder
            )
        }
        val retainedLocal = previousTracks.filter { oldTrack ->
            oldTrack.yandexId == null ||
                oldTrack.addedManually ||
                (!playlist.removeMissingOnSync && oldTrack.yandexId !in remoteIds)
        }
        val tracks = (mergedRemote + retainedLocal).distinctBy { it.id }
        replaceSyncedPlaylist(playlist, previousTracks, tracks)
        ImportResult(1, mergedRemote.count { it.yandexId !in previousByYandexId }, emptyList())
    }

    /**
     * Replaces the synced playlist first, then removes managed files belonging only
     * to entries that disappeared. Cleanup runs after the DB update so shared files
     * still referenced by favorites or another playlist are never deleted.
     */
    internal suspend fun replaceSyncedPlaylist(
        playlist: PlaylistEntity,
        previousTracks: List<TrackEntity>,
        syncedTracks: List<TrackEntity>
    ) {
        val retainedIds = syncedTracks.mapTo(mutableSetOf()) { it.id }
        val removedTracks = previousTracks.filterNot { it.id in retainedIds }
        dao.replacePlaylist(playlist, syncedTracks)
        removedTracks.forEach { removeManagedAudio(it) }
    }


    fun isVkPlaylistLink(url: String): Boolean = VkClient().isPlaylistLink(url)
    fun isVkTrackLink(url: String): Boolean = VkClient().isTrackLink(url)

    suspend fun importVkLink(url: String): ImportResult = withContext(Dispatchers.IO) {
        val client = VkClient()
        when {
            client.isPlaylistLink(url) -> importVkPlaylist(url)
            client.isTrackLink(url) -> {
                val track = client.importTrack(url)
                if (dao.findTrackByVkAudioId(track.vkAudioId.orEmpty()) != null) {
                    ImportResult(0, 0, listOf("Этот трек VK уже есть в библиотеке."))
                } else {
                    val playlist = dao.findSinglesBucket() ?: PlaylistEntity(
                        id = UUID.randomUUID().toString(),
                        title = "Отдельные треки",
                        isSinglesBucket = true,
                        sortOrder = Int.MAX_VALUE
                    ).also { dao.upsertPlaylist(it) }
                    val current = dao.getTracks(playlist.id)
                    dao.upsertTracks(listOf(track.copy(
                        playlistId = playlist.id,
                        sortOrder = (current.maxOfOrNull { it.sortOrder } ?: -1) + 1
                    )))
                    ImportResult(1, 1, emptyList())
                }
            }
            else -> throw IllegalArgumentException("Ссылка должна вести на публичный плейлист или трек VK.")
        }
    }

    suspend fun importVkPlaylist(url: String): ImportResult = withContext(Dispatchers.IO) {
        val imported = VkClient().importPlaylist(url)
        val existing = dao.findPlaylistBySourceUrl(imported.sourceUrl)
        val playlistId = existing?.id ?: UUID.randomUUID().toString()
        val playlist = PlaylistEntity(
            id = playlistId,
            title = existing?.title?.takeIf { it.isNotBlank() } ?: imported.title,
            sourceUrl = imported.sourceUrl,
            lastSyncedAt = System.currentTimeMillis(),
            removeMissingOnSync = existing?.removeMissingOnSync ?: false,
            customCoverPath = existing?.customCoverPath,
            coverUrl = existing?.coverUrl ?: imported.coverUrl,
            isSinglesBucket = false,
            sortOrder = existing?.sortOrder ?: 0,
            isPinned = existing?.isPinned ?: false
        )
        val previous = existing?.let { dao.getTracks(playlistId) }.orEmpty()
        val previousById = previous.filter { it.vkAudioId != null }.associateBy { it.vkAudioId }
        var nextOrder = (previous.maxOfOrNull { it.sortOrder } ?: -1) + 1
        val remoteIds = imported.tracks.mapNotNull { it.vkAudioId }.toSet()
        val merged = imported.tracks.map { remote ->
            val old = remote.vkAudioId?.let(previousById::get)
            mergeSyncedTrack(remote, old, playlistId, nextOrder++)
        }
        val retained = previous.filter { old ->
            old.vkAudioId == null || old.addedManually ||
                (!playlist.removeMissingOnSync && old.vkAudioId !in remoteIds)
        }
        replaceSyncedPlaylist(playlist, previous, (merged + retained).distinctBy { it.id })
        ImportResult(1, merged.count { it.vkAudioId !in previousById }, emptyList())
    }

    suspend fun linkVkAudio(track: TrackEntity, rawUrl: String): TrackEntity = withContext(Dispatchers.IO) {
        require(track.source != TrackSource.APPLE_MUSIC) {
            "Треки Apple Music нельзя связывать с аудио других источников."
        }
        val linked = VkClient().importTrack(rawUrl)
        val updated = track.copy(
            vkAudioId = linked.vkAudioId,
            localUri = null,
            localFilename = null,
            offlineDownload = false,
            durationMs = if (track.durationMs > 0L) track.durationMs else linked.durationMs,
            coverUrl = track.coverUrl ?: linked.coverUrl,
            coverPath = null
        )
        removeManagedAudio(track)
        dao.upsertTracks(listOf(updated))
        updated
    }

    suspend fun linkLocalAudio(track: TrackEntity, uri: Uri): TrackEntity = withContext(Dispatchers.IO) {
        require(track.source != TrackSource.APPLE_MUSIC) {
            "Треки Apple Music нельзя связывать с локальными аудиофайлами."
        }
        val directory = File(context.filesDir, "audio/${track.playlistId}").apply { mkdirs() }
        val id = UUID.randomUUID().toString()
        val extension = displayName(uri).substringAfterLast('.', "audio").lowercase()
            .takeIf { it in audioExtensions } ?: "audio"
        val filename = "$id.$extension"
        val destination = File(directory, filename)
        var coverPath: String? = null
        try {
            val input = context.contentResolver.openInputStream(uri)
                ?: throw IllegalArgumentException("Не удалось открыть выбранный аудиофайл.")
            input.use { source -> destination.outputStream().buffered().use { output -> source.copyTo(output) } }
            require(destination.length() > 1024L) { "Файл пустой или слишком маленький." }

            val retriever = MediaMetadataRetriever()
            val duration: Long
            try {
                retriever.setDataSource(destination.absolutePath)
                duration = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                    ?.toLongOrNull() ?: 0L
                val mime = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_MIMETYPE)
                require(duration > 0L || mime?.startsWith("audio/", ignoreCase = true) == true) {
                    "Выбранный файл не распознан как аудио."
                }
                retriever.embeddedPicture?.let { bytes ->
                    val cover = File(directory, "$id.cover")
                    cover.writeBytes(bytes)
                    coverPath = cover.absolutePath
                }
            } finally {
                retriever.release()
            }

            val updated = track.copy(
                localUri = Uri.fromFile(destination).toString(),
                localFilename = filename,
                coverPath = coverPath,
                durationMs = if (track.durationMs > 0L) track.durationMs else duration,
                offlineDownload = false
            )
            removeManagedAudio(track)
            dao.upsertTracks(listOf(updated))
            updated
        } catch (error: Throwable) {
            destination.delete()
            coverPath?.let { File(it).delete() }
            throw error
        }
    }

    suspend fun unlinkLocalAudio(track: TrackEntity): TrackEntity = withContext(Dispatchers.IO) {
        require(track.source != TrackSource.LOCAL) {
            "Локальный трек нельзя отвязать от собственного аудиофайла."
        }
        require(!track.offlineDownload) {
            "Для скачанного трека используй действие «Удалить скачанный файл»."
        }
        val updated = track.copy(localUri = null, localFilename = null, coverPath = null)
        removeManagedAudio(track)
        dao.upsertTracks(listOf(updated))
        updated
    }

    private suspend fun removeManagedAudio(track: TrackEntity) {
        if (track.offlineDownload) {
            track.localFilename?.let { filename ->
                if (dao.countTracksUsingLocalFilename(filename, track.id) == 0) {
                    File(File(context.filesDir, "offline"), filename).delete()
                }
            }
        } else {
            val uri = track.localUri
            val rawUri = uri?.let { runCatching { Uri.parse(it) }.getOrNull() }
            if (uri != null && dao.countTracksUsingLocalUri(uri, track.id) == 0 && rawUri?.scheme == "file") {
                val file = rawUri.path?.let(::File)
                val root = File(context.filesDir, "audio").canonicalFile
                if (file != null) {
                    val canonical = runCatching { file.canonicalFile }.getOrNull()
                    if (canonical != null && canonical.path.startsWith(root.path + File.separator)) {
                        canonical.delete()
                    }
                }
            }
        }
        track.coverPath?.let { path ->
            if (dao.countTracksUsingCoverPath(path, track.id) == 0) {
                val file = File(path)
                val root = File(context.filesDir, "audio").canonicalFile
                val canonical = runCatching { file.canonicalFile }.getOrNull()
                if (canonical != null && canonical.path.startsWith(root.path + File.separator)) canonical.delete()
            }
        }
    }

    suspend fun toggleFavorite(track: TrackEntity) = withContext(Dispatchers.IO) {
        val favorites = dao.getPlaylist(LibraryIds.FAVORITES) ?: PlaylistEntity(
            id = LibraryIds.FAVORITES,
            title = "Избранное",
            sortOrder = Int.MIN_VALUE
        ).also { dao.upsertPlaylist(it) }
        val existing = dao.getTracks(favorites.id).firstOrNull { it.favoriteKey == track.favoriteKey }
        if (existing != null) {
            dao.deleteTrack(existing.id)
        } else {
            dao.upsertTracks(listOf(track.copy(
                id = UUID.randomUUID().toString(),
                playlistId = favorites.id,
                addedManually = true,
                sortOrder = 0
            )))
        }
    }

    suspend fun transferTracks(tracks: List<TrackEntity>, targetPlaylistId: String, move: Boolean) = withContext(Dispatchers.IO) {
        val existing = dao.getTracks(targetPlaylistId)
        var nextOrder = (existing.maxOfOrNull { it.sortOrder } ?: -1) + 1
        val transferred = tracks.filter { !move || it.playlistId != targetPlaylistId }.map { track ->
            val result = track.copy(
                id = if (move) track.id else UUID.randomUUID().toString(),
                playlistId = targetPlaylistId,
                sortOrder = nextOrder++
            )
            result
        }
        if (transferred.isNotEmpty()) dao.upsertTracks(transferred)
    }

    suspend fun importAudio(uris: List<Uri>): ImportResult = withContext(Dispatchers.IO) {
        val playlist = dao.findSinglesBucket() ?: PlaylistEntity(
            id = UUID.randomUUID().toString(),
            title = "Отдельные треки",
            isSinglesBucket = true,
            sortOrder = 0
        ).also { dao.upsertPlaylist(it) }

        val imported = mutableListOf<TrackEntity>()
        val failures = mutableListOf<String>()
        uris.forEachIndexed { index, uri ->
            runCatching { copyTrack(uri, playlist.id, index) }
                .onSuccess { imported += it }
                .onFailure { failures += "${displayName(uri)}: ${it.localizedMessage ?: "ошибка чтения"}" }
        }
        dao.upsertTracks(imported)
        ImportResult(if (imported.isEmpty()) 0 else 1, imported.size, failures.take(5))
    }

    suspend fun importFolder(treeUri: Uri): ImportResult = withContext(Dispatchers.IO) {
        val root = DocumentFile.fromTreeUri(context, treeUri)
            ?: return@withContext ImportResult(0, 0, listOf("Не удалось открыть выбранную папку"))
        val groups = linkedMapOf<String, MutableList<Uri>>()
        collectAudio(root, root.name ?: "Музыка", groups)
        val failures = mutableListOf<String>()
        var playlistCount = 0
        var trackCount = 0
        groups.forEach { (folderName, uris) ->
            val playlist = PlaylistEntity(
                id = UUID.randomUUID().toString(),
                title = folderName,
                sortOrder = Int.MAX_VALUE - groups.size + playlistCount
            )
            dao.upsertPlaylist(playlist)
            val tracks = uris.mapIndexedNotNull { index, uri ->
                runCatching { copyTrack(uri, playlist.id, index) }
                    .onSuccess { trackCount++ }
                    .onFailure { failures += "${displayName(uri)}: ${it.localizedMessage ?: "ошибка чтения"}" }
                    .getOrNull()
            }
            dao.upsertTracks(tracks)
            if (tracks.isNotEmpty()) playlistCount++ else dao.deletePlaylist(playlist.id)
        }
        ImportResult(playlistCount, trackCount, failures.take(5))
    }

    private fun collectAudio(
        directory: DocumentFile,
        rootName: String,
        groups: MutableMap<String, MutableList<Uri>>
    ) {
        directory.listFiles().forEach { child ->
            if (child.isDirectory) {
                collectAudio(child, child.name ?: rootName, groups)
            } else if (child.isFile && child.name?.substringAfterLast('.', "")?.lowercase()?.let { it in audioExtensions } == true) {
                groups.getOrPut(directory.name ?: rootName) { mutableListOf() }.add(child.uri)
            }
        }
    }

    private fun copyTrack(uri: Uri, playlistId: String, order: Int): TrackEntity {
        val folder = File(context.filesDir, "audio/$playlistId").apply { mkdirs() }
        val id = UUID.randomUUID().toString()
        val name = "$id.${displayName(uri).substringAfterLast('.', "audio")}"
        val destination = File(folder, name)
        context.contentResolver.openInputStream(uri).use { input ->
            requireNotNull(input) { "Не удалось открыть файл" }.use { source ->
                destination.outputStream().use { output -> source.copyTo(output) }
            }
        }

        val retriever = MediaMetadataRetriever()
        val title: String
        val artist: String
        val duration: Long
        var coverPath: String? = null
        try {
            retriever.setDataSource(context, Uri.fromFile(destination))
            title = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_TITLE)
                ?: displayName(uri).substringBeforeLast('.')
            artist = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ARTIST)
                ?: "Неизвестный исполнитель"
            duration = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L
            retriever.embeddedPicture?.let { bytes ->
                val cover = File(folder, "$id.cover")
                cover.writeBytes(bytes)
                coverPath = cover.absolutePath
            }
        } finally {
            retriever.release()
        }
        return TrackEntity(
            id = id,
            playlistId = playlistId,
            source = TrackSource.LOCAL,
            artist = artist,
            title = title,
            durationMs = duration,
            localUri = Uri.fromFile(destination).toString(),
            localFilename = name,
            coverPath = coverPath,
            sortOrder = order
        )
    }

    private fun displayName(uri: Uri): String {
        val projection = arrayOf(android.provider.OpenableColumns.DISPLAY_NAME)
        context.contentResolver.query(uri, projection, null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) return cursor.getString(0) ?: "audio"
        }
        return uri.lastPathSegment ?: "audio"
    }
}
