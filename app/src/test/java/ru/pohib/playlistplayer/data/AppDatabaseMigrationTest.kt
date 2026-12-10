package ru.pohib.playlistplayer.data

import androidx.room.Room
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class AppDatabaseMigrationTest {
    @Test
    fun migratesLegacyVersionThreePlaylistDefaultWithoutLosingPinnedState() = runBlocking {
        val context = RuntimeEnvironment.getApplication()
        val databaseName = "playlist-player-migration-v3-test.db"
        context.deleteDatabase(databaseName)

        val legacy = context.openOrCreateDatabase(databaseName, 0, null)
        try {
            legacy.execSQL(
                """
                CREATE TABLE playlists (
                    id TEXT NOT NULL PRIMARY KEY,
                    title TEXT NOT NULL,
                    sourceUrl TEXT,
                    lastSyncedAt INTEGER,
                    removeMissingOnSync INTEGER NOT NULL,
                    customCoverPath TEXT,
                    isSinglesBucket INTEGER NOT NULL,
                    sortOrder INTEGER NOT NULL,
                    isPinned INTEGER NOT NULL
                )
                """.trimIndent()
            )
            legacy.execSQL(
                """
                CREATE TABLE tracks (
                    id TEXT NOT NULL PRIMARY KEY,
                    playlistId TEXT NOT NULL,
                    source TEXT NOT NULL,
                    artist TEXT NOT NULL,
                    title TEXT NOT NULL,
                    durationMs INTEGER NOT NULL,
                    coverUrl TEXT,
                    vkAudioId TEXT,
                    localUri TEXT,
                    localFilename TEXT,
                    coverPath TEXT,
                    offlineDownload INTEGER NOT NULL,
                    addedManually INTEGER NOT NULL,
                    yandexId TEXT,
                    yandexUrl TEXT,
                    appleMusicId TEXT,
                    appleMusicUrl TEXT,
                    sortOrder INTEGER NOT NULL
                )
                """.trimIndent()
            )
            legacy.execSQL(
                """
                INSERT INTO playlists (
                    id, title, sourceUrl, lastSyncedAt, removeMissingOnSync,
                    customCoverPath, isSinglesBucket, sortOrder, isPinned
                ) VALUES ('pinned-playlist', 'Pinned playlist', NULL, NULL, 0, NULL, 0, 7, 1)
                """.trimIndent()
            )
            legacy.version = 3
        } finally {
            legacy.close()
        }

        val migrated = Room.databaseBuilder(context, AppDatabase::class.java, databaseName)
            .addMigrations(*AppDatabase.ALL_MIGRATIONS)
            .allowMainThreadQueries()
            .build()
        try {
            val playlist = migrated.playlistDao().getPlaylist("pinned-playlist")
            assertEquals(6, migrated.openHelper.readableDatabase.version)
            assertEquals("Pinned playlist", playlist?.title)
            assertEquals(true, playlist?.isPinned)

            val trackColumns = migrated.openHelper.readableDatabase.query("PRAGMA table_info(tracks)")
            try {
                val nameIndex = trackColumns.getColumnIndexOrThrow("name")
                var hasSpotifyId = false
                while (trackColumns.moveToNext()) {
                    if (trackColumns.getString(nameIndex) == "spotifyId") {
                        hasSpotifyId = true
                        break
                    }
                }
                assertEquals(true, hasSpotifyId)
            } finally {
                trackColumns.close()
            }

            val columns = migrated.openHelper.readableDatabase.query("PRAGMA table_info(playlists)")
            try {
                var pinnedDefault: String? = null
                val nameIndex = columns.getColumnIndexOrThrow("name")
                val defaultIndex = columns.getColumnIndexOrThrow("dflt_value")
                while (columns.moveToNext()) {
                    if (columns.getString(nameIndex) == "isPinned") {
                        pinnedDefault = columns.getString(defaultIndex)
                        break
                    }
                }
                assertEquals("0", pinnedDefault)
            } finally {
                columns.close()
            }
        } finally {
            migrated.close()
            context.deleteDatabase(databaseName)
        }
    }

    @Test
    fun migratesVersionOneDatabaseToLatestWithoutLosingLibraryData() = runBlocking {
        val context = RuntimeEnvironment.getApplication()
        val databaseName = "playlist-player-migration-v1-test.db"
        context.deleteDatabase(databaseName)

        val legacy = context.openOrCreateDatabase(databaseName, 0, null)
        try {
            legacy.execSQL(
                """
                CREATE TABLE playlists (
                    id TEXT NOT NULL PRIMARY KEY,
                    title TEXT NOT NULL,
                    sourceUrl TEXT,
                    lastSyncedAt INTEGER,
                    removeMissingOnSync INTEGER NOT NULL,
                    customCoverPath TEXT,
                    isSinglesBucket INTEGER NOT NULL,
                    sortOrder INTEGER NOT NULL
                )
                """.trimIndent()
            )
            legacy.execSQL(
                """
                CREATE TABLE tracks (
                    id TEXT NOT NULL PRIMARY KEY,
                    playlistId TEXT NOT NULL,
                    source TEXT NOT NULL,
                    artist TEXT NOT NULL,
                    title TEXT NOT NULL,
                    durationMs INTEGER NOT NULL,
                    coverUrl TEXT,
                    vkAudioId TEXT,
                    localUri TEXT,
                    localFilename TEXT,
                    coverPath TEXT,
                    offlineDownload INTEGER NOT NULL,
                    addedManually INTEGER NOT NULL,
                    yandexId TEXT,
                    yandexUrl TEXT,
                    sortOrder INTEGER NOT NULL
                )
                """.trimIndent()
            )
            legacy.execSQL(
                """
                INSERT INTO playlists (
                    id, title, sourceUrl, lastSyncedAt, removeMissingOnSync,
                    customCoverPath, isSinglesBucket, sortOrder
                ) VALUES ('legacy-playlist', 'Legacy playlist', NULL, NULL, 0, NULL, 0, 4)
                """.trimIndent()
            )
            legacy.execSQL(
                """
                INSERT INTO tracks (
                    id, playlistId, source, artist, title, durationMs, coverUrl,
                    vkAudioId, localUri, localFilename, coverPath, offlineDownload,
                    addedManually, yandexId, yandexUrl, sortOrder
                ) VALUES (
                    'legacy-track', 'legacy-playlist', 'YANDEX', 'Legacy artist',
                    'Legacy track', 123000, NULL, NULL, NULL, NULL, NULL, 0,
                    0, 'legacy-yandex-id', NULL, 2
                )
                """.trimIndent()
            )
            legacy.version = 1
        } finally {
            legacy.close()
        }

        val migrated = Room.databaseBuilder(context, AppDatabase::class.java, databaseName)
            .addMigrations(*AppDatabase.ALL_MIGRATIONS)
            .allowMainThreadQueries()
            .build()
        try {
            val dao = migrated.playlistDao()
            val playlist = dao.getPlaylist("legacy-playlist")
            val track = dao.getTrack("legacy-track")

            assertEquals(6, migrated.openHelper.readableDatabase.version)
            assertEquals("Legacy playlist", playlist?.title)
            assertEquals(false, playlist?.isPinned)
            assertEquals("Legacy track", track?.title)
            assertEquals("legacy-yandex-id", track?.yandexId)
            assertEquals(null, track?.appleMusicId)
            assertEquals(null, track?.appleMusicUrl)
            assertEquals(null, track?.spotifyId)
        } finally {
            migrated.close()
            context.deleteDatabase(databaseName)
        }
    }
}
