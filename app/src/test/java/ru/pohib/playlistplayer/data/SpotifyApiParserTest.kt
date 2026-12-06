package ru.pohib.playlistplayer.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SpotifyApiParserTest {
    @Test
    fun parsesPlaylistMetadataAndPagination() {
        val page = parseSpotifyPlaylistPage(
            """{"items":[{"id":"abc123","name":"Road","tracks":{"total":17},"images":[{"url":"https://img.test/cover.jpg"}],"external_urls":{"spotify":"https://open.spotify.com/playlist/0123456789012345678901"}}],"next":"https://api.spotify.com/v1/me/playlists?offset=50"}"""
        )
        assertEquals(1, page.items.size)
        assertEquals("abc123", page.items.single().id)
        assertEquals("Road", page.items.single().name)
        assertEquals(17, page.items.single().trackCount)
        assertEquals("https://img.test/cover.jpg", page.items.single().imageUrl)
        assertTrue(page.next!!.contains("offset=50"))
    }

    @Test
    fun parsesSavedTrackWrapperAndCombinesArtists() {
        val page = parseSpotifyTrackPage(
            """{"items":[{"added_at":"2026-12-01T10:00:00Z","track":{"id":"track01","name":"Song","duration_ms":183000,"artists":[{"name":"Artist A"},{"name":"Artist B"}],"album":{"name":"Album","images":[{"url":"https://img.test/a.jpg"}]},"external_urls":{"spotify":"https://open.spotify.com/track/track01"}}}],"next":null}"""
        )
        val track = page.items.single()
        assertEquals("track01", track.id)
        assertEquals("Song", track.title)
        assertEquals("Artist A, Artist B", track.artist)
        assertEquals("Album", track.album)
        assertEquals(183000L, track.durationMs)
        assertEquals("https://img.test/a.jpg", track.coverUrl)
        assertNull(page.next)
    }

    @Test
    fun skipsLocalAndMalformedTracksAndToleratesMissingMetadata() {
        val page = parseSpotifyTrackPage(
            """{"items":[{"track":{"is_local":true,"name":"Local"}},{"track":{"id":"track02","name":"Minimal","artists":[],"duration_ms":-10}},{"track":{"name":"Missing ID"}}],"next":""}"""
        )
        assertEquals(1, page.items.size)
        assertEquals("Неизвестный исполнитель", page.items.single().artist)
        assertEquals(0L, page.items.single().durationMs)
        assertNull(page.items.single().coverUrl)
        assertNull(page.next)
    }

    @Test
    fun buildsSpotifyWebLinksOnlyForValidTrackIds() {
        assertEquals("https://open.spotify.com/track/0123456789012345678901", spotifyTrackWebUrl("0123456789012345678901"))
        assertNull(spotifyTrackWebUrl("bad/id"))
        assertNull(spotifyTrackWebUrl("short"))
    }

    @Test
    fun buildsSpotifyPlaylistWebLinksOnlyForValidIds() {
        assertEquals("https://open.spotify.com/playlist/0123456789012345678901", spotifyPlaylistWebUrl("0123456789012345678901"))
        assertNull(spotifyPlaylistWebUrl("bad/id"))
        assertNull(spotifyPlaylistWebUrl(""))
    }

    @Test
    fun skipsMalformedPlaylistsAndHandlesEmptyPages() {
        val page = parseSpotifyPlaylistPage("""{"items":[null,{"name":"No ID"}],"next":null}""")
        assertTrue(page.items.isEmpty())
        assertNull(page.next)
    }
}
