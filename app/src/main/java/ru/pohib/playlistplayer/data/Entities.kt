package ru.pohib.playlistplayer.data

import androidx.room.ColumnInfo
import androidx.room.Entity
import androidx.room.PrimaryKey
import androidx.room.TypeConverter
import androidx.room.TypeConverters

enum class TrackSource { VK, LOCAL, YANDEX, APPLE_MUSIC, SPOTIFY }

object LibraryIds {
    const val FAVORITES = "00000000-0000-0000-0000-00000000FA70"
}

class DatabaseConverters {
    @TypeConverter fun sourceToString(value: TrackSource): String = value.name
    @TypeConverter fun stringToSource(value: String): TrackSource = TrackSource.valueOf(value)
}

@Entity(tableName = "playlists")
data class PlaylistEntity(
    @PrimaryKey val id: String,
    val title: String,
    val sourceUrl: String? = null,
    val lastSyncedAt: Long? = null,
    val removeMissingOnSync: Boolean = false,
    val customCoverPath: String? = null,
    val coverUrl: String? = null,
    val isSinglesBucket: Boolean = false,
    val sortOrder: Int = 0,
    @ColumnInfo(defaultValue = "0") val isPinned: Boolean = false
)

@Entity(tableName = "tracks")
data class TrackEntity(
    @PrimaryKey val id: String,
    val playlistId: String,
    val source: TrackSource,
    val artist: String,
    val title: String,
    val durationMs: Long = 0,
    val coverUrl: String? = null,
    val vkAudioId: String? = null,
    val localUri: String? = null,
    val localFilename: String? = null,
    val coverPath: String? = null,
    val offlineDownload: Boolean = false,
    val addedManually: Boolean = false,
    val yandexId: String? = null,
    val yandexUrl: String? = null,
    val appleMusicId: String? = null,
    val appleMusicUrl: String? = null,
    val spotifyId: String? = null,
    val sortOrder: Int = 0
) {
    val isPlayable: Boolean get() = localUri != null || localFilename != null ||
        vkAudioId != null || (source == TrackSource.YANDEX && yandexId != null)
    val favoriteKey: String get() = vkAudioId?.let { "vk:$it" }
        ?: yandexId?.let { "ym:$it" }
        ?: appleMusicId?.let { "apple:$it" }
        ?: spotifyId?.let { "spotify:$it" }
        ?: "meta:${artist.lowercase()}|${title.lowercase()}|${durationMs}"
}
