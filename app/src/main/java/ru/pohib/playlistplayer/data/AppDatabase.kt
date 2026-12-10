package ru.pohib.playlistplayer.data

import android.content.Context
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.migration.Migration
import androidx.sqlite.db.SupportSQLiteDatabase
import androidx.room.TypeConverters

@Database(
    entities = [PlaylistEntity::class, TrackEntity::class],
    version = 6,
    exportSchema = true
)
@TypeConverters(DatabaseConverters::class)
abstract class AppDatabase : RoomDatabase() {
    abstract fun playlistDao(): PlaylistDao

    companion object {
        internal val MIGRATION_1_2 = object : Migration(1, 2) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL("ALTER TABLE tracks ADD COLUMN appleMusicId TEXT")
                db.execSQL("ALTER TABLE tracks ADD COLUMN appleMusicUrl TEXT")
            }
        }

        internal val MIGRATION_2_3 = object : Migration(2, 3) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL("ALTER TABLE playlists ADD COLUMN isPinned INTEGER NOT NULL DEFAULT 0")
            }
        }

        // Older v3 installs contain isPinned without SQLite DEFAULT 0 even though
        // the current Room entity requires it. Rebuild the table so the physical
        // schema (not just Room's identity hash) matches the exported entity schema.
        internal val MIGRATION_3_4 = object : Migration(3, 4) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL(
                    """
                    CREATE TABLE playlists_new (
                        id TEXT NOT NULL PRIMARY KEY,
                        title TEXT NOT NULL,
                        sourceUrl TEXT,
                        lastSyncedAt INTEGER,
                        removeMissingOnSync INTEGER NOT NULL,
                        customCoverPath TEXT,
                        isSinglesBucket INTEGER NOT NULL,
                        sortOrder INTEGER NOT NULL,
                        isPinned INTEGER NOT NULL DEFAULT 0
                    )
                    """.trimIndent()
                )
                db.execSQL(
                    """
                    INSERT INTO playlists_new (
                        id, title, sourceUrl, lastSyncedAt, removeMissingOnSync,
                        customCoverPath, isSinglesBucket, sortOrder, isPinned
                    )
                    SELECT
                        id, title, sourceUrl, lastSyncedAt, removeMissingOnSync,
                        customCoverPath, isSinglesBucket, sortOrder, isPinned
                    FROM playlists
                    """.trimIndent()
                )
                db.execSQL("DROP TABLE playlists")
                db.execSQL("ALTER TABLE playlists_new RENAME TO playlists")
            }
        }

        internal val MIGRATION_4_5 = object : Migration(4, 5) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL("ALTER TABLE tracks ADD COLUMN spotifyId TEXT")
            }
        }

        internal val MIGRATION_5_6 = object : Migration(5, 6) {
            override fun migrate(db: SupportSQLiteDatabase) {
                db.execSQL("ALTER TABLE playlists ADD COLUMN coverUrl TEXT")
                db.execSQL("UPDATE tracks SET title = 'Без названия' WHERE lower(trim(title)) = 'null' OR trim(title) = ''")
            }
        }

        internal val ALL_MIGRATIONS = arrayOf(
            MIGRATION_1_2,
            MIGRATION_2_3,
            MIGRATION_3_4,
            MIGRATION_4_5,
            MIGRATION_5_6
        )

        @Volatile private var instance: AppDatabase? = null
        fun get(context: Context): AppDatabase = instance ?: synchronized(this) {
            instance ?: Room.databaseBuilder(
                context.applicationContext,
                AppDatabase::class.java,
                "playlist-player.db"
            ).addMigrations(*ALL_MIGRATIONS).build().also { instance = it }
        }
    }
}
