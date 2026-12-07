package ru.pohib.playlistplayer.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class YandexLikedPlaylistTest {
    @Test
    fun addsLikedPlaylistWhenYandexOmitsItFromPlaylistList() {
        val existing = listOf(
            YandexAccountPlaylist("42:7", "Избранное", "https://music.yandex.ru/users/42/playlists/7", 12, null)
        )

        val result = appendYandexLikedPlaylist("42", existing, 35)

        val liked = result.single { it.id == "42:3" }
        assertEquals("Мне нравится", liked.title)
        assertEquals("https://music.yandex.ru/users/42/playlists/3", liked.url)
        assertEquals(35, liked.trackCount)
        assertEquals(null, liked.coverUrl)
        assertEquals(2, result.size)
    }

    @Test
    fun doesNotDuplicateLikedPlaylistAlreadyReturnedByApi() {
        val liked = YandexAccountPlaylist(
            "42:3", "Мне нравится", "https://music.yandex.ru/users/42/playlists/3", 9, null
        )

        val result = appendYandexLikedPlaylist("42", listOf(liked), 100)

        assertEquals(1, result.size)
        assertEquals(9, result.single().trackCount)
    }

    @Test
    fun keepsLikedPlaylistVisibleWhenLikesCountCannotBeLoaded() {
        val result = appendYandexLikedPlaylist("42", emptyList(), null)

        assertTrue(result.any { it.id == "42:3" })
        assertEquals(0, result.single().trackCount)
    }

    @Test
    fun clampsInvalidLikedTrackCountToZeroAndSortsPlaylists() {
        val result = appendYandexLikedPlaylist(
            "42",
            listOf(YandexAccountPlaylist("42:9", "Яркое", "https://example.test", 1, null)),
            -5
        )

        assertEquals(listOf("Мне нравится", "Яркое"), result.map { it.title })
        assertEquals(0, result.first().trackCount)
    }
}
