package ru.pohib.playlistplayer

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat
import android.net.Uri
import android.os.Bundle
import android.os.Build
import android.view.HapticFeedbackConstants
import android.view.WindowManager
import java.util.UUID
import java.io.File
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.LocalMinimumInteractiveComponentSize
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.DropdownMenu
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items as gridItems
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.DeleteOutline
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.LibraryMusic
import androidx.compose.material.icons.filled.MoreHoriz
import androidx.compose.material.icons.filled.OpenInFull
import androidx.compose.material.icons.filled.QueueMusic
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material.icons.filled.VolumeOff
import androidx.compose.material.icons.filled.VolumeUp
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.RadioButtonUnchecked
import ru.pohib.playlistplayer.data.PlaylistSelection
import ru.pohib.playlistplayer.data.spotifyTrackWebUrl
import ru.pohib.playlistplayer.data.spotifyPlaylistWebUrl
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.blur
import androidx.compose.ui.graphics.Brush
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.HazeStyle
import dev.chrisbanes.haze.HazeTint
import dev.chrisbanes.haze.haze
import dev.chrisbanes.haze.hazeChild
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.lifecycleScope
import coil.compose.AsyncImage
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.PlaybackParameters
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import ru.pohib.playlistplayer.data.AppDatabase
import ru.pohib.playlistplayer.data.AppleMusicClient
import ru.pohib.playlistplayer.data.LibraryRepository
import ru.pohib.playlistplayer.data.YandexOAuthClient
import ru.pohib.playlistplayer.data.YandexTokenStore
import ru.pohib.playlistplayer.data.SpotifyOAuthClient
import ru.pohib.playlistplayer.data.SpotifyTokenStore
import ru.pohib.playlistplayer.data.YandexMusicClient
import ru.pohib.playlistplayer.data.VkClient
import ru.pohib.playlistplayer.data.LibraryIds
import ru.pohib.playlistplayer.data.PlaylistEntity
import ru.pohib.playlistplayer.data.TrackEntity
import ru.pohib.playlistplayer.data.TrackSource
import ru.pohib.playlistplayer.playback.PlaybackService
import ru.pohib.playlistplayer.playback.PlaybackQueueState
import ru.pohib.playlistplayer.playback.PlaybackQueueStateStore
import ru.pohib.playlistplayer.playback.ListeningHistoryStore
import ru.pohib.playlistplayer.playback.ListeningHistoryDisplayPreferences
import ru.pohib.playlistplayer.playback.ListeningHistoryDisplaySettings
import ru.pohib.playlistplayer.playback.AudioEffectsController
import ru.pohib.playlistplayer.playback.AudioSpectrumCapture
import ru.pohib.playlistplayer.playback.ParametricEqParameters
import ru.pohib.playlistplayer.playback.ParametricEqSettings

private data class AppColorPalette(
    val primary: Color,
    val secondary: Color,
    val backgroundTop: Color,
    val backgroundBottom: Color,
    val panel: Color,
    val panelVariant: Color,
    val surfaceDim: Color,
    val surfaceBright: Color
)

private val AccentPalettes = mapOf(
    "default" to AppColorPalette(
        Color(0xFFFF4D8F), Color(0xFF7861FF),
        Color(0xFF0B0812), Color(0xFF1D1027),
        Color(0xE61A1025), Color(0xFF30203D),
        Color(0xFF100A18), Color(0xFF3A2948)
    ),
    "pink" to AppColorPalette(
        Color(0xFFFF3D8C), Color(0xFFC240DB),
        Color(0xFF0B0812), Color(0xFF1D1027),
        Color(0xE61A1025), Color(0xFF30203D),
        Color(0xFF100A18), Color(0xFF3A2948)
    ),
    "violet" to AppColorPalette(
        Color(0xFF9E5CFF), Color(0xFF594FEA),
        Color(0xFF0B0915), Color(0xFF1A1030),
        Color(0xE6171128), Color(0xFF2D2348),
        Color(0xFF100B1D), Color(0xFF382D55)
    ),
    "blue" to AppColorPalette(
        Color(0xFF3894FF), Color(0xFF38D1EB),
        Color(0xFF07111C), Color(0xFF0D2030),
        Color(0xE6101E2C), Color(0xFF20384B),
        Color(0xFF091521), Color(0xFF294457)
    ),
    "mint" to AppColorPalette(
        Color(0xFF33D1A8), Color(0xFF3DA8EF),
        Color(0xFF071510), Color(0xFF10251F),
        Color(0xE611211C), Color(0xFF234137),
        Color(0xFF091812), Color(0xFF2B4B40)
    )
)
private fun blendColor(base: Color, tint: Color, amount: Float): Color = Color(
    red = base.red + (tint.red - base.red) * amount,
    green = base.green + (tint.green - base.green) * amount,
    blue = base.blue + (tint.blue - base.blue) * amount,
    alpha = base.alpha
)

private fun accentTitleFor(name: String, appearance: String): String = when (appearance to name) {
    "graphite" to "default" -> "Янтарь"
    "graphite" to "pink" -> "Лёд"
    "graphite" to "violet" -> "Орхидея"
    "graphite" to "blue" -> "Нефрит"
    "graphite" to "mint" -> "Коралл"
    "light" to "default" -> "Терракота"
    "light" to "pink" -> "Океан"
    "light" to "violet" -> "Лаванда"
    "light" to "blue" -> "Роза"
    "light" to "mint" -> "Олива"
    else -> when (name) {
        "default" -> "По умолчанию"
        "pink" -> "Розовый"
        "violet" -> "Фиолетовый"
        "blue" -> "Синий"
        "mint" -> "Мятный"
        else -> "По умолчанию"
    }
}

private fun accentColorsFor(name: String, appearance: String): Pair<Color, Color> {
    if (appearance == "classic") {
        val palette = AccentPalettes[name] ?: AccentPalettes.getValue("pink")
        return palette.primary to palette.secondary
    }
    return when (appearance to name) {
        "graphite" to "default" -> Color(0xFFF6C177) to Color(0xFFE07A5F)
        "graphite" to "pink" -> Color(0xFF7DD3FC) to Color(0xFF6366F1)
        "graphite" to "violet" -> Color(0xFFD8A4FF) to Color(0xFF9B6BCE)
        "graphite" to "blue" -> Color(0xFFC4D96C) to Color(0xFF4FA58A)
        "graphite" to "mint" -> Color(0xFFFF8A8A) to Color(0xFFC45B72)
        "light" to "default" -> Color(0xFFE76F51) to Color(0xFFF4A261)
        "light" to "pink" -> Color(0xFF2A9D8F) to Color(0xFF52B7C5)
        "light" to "violet" -> Color(0xFF8B7CF6) to Color(0xFFC084FC)
        "light" to "blue" -> Color(0xFFE85D75) to Color(0xFFF4A6B7)
        "light" to "mint" -> Color(0xFF718C45) to Color(0xFFB6A85A)
        else -> Color(0xFFCC477B) to Color(0xFF6556C8)
    }
}
private var selectedAccentName by mutableStateOf("pink")
private var currentPalette by mutableStateOf(AccentPalettes.getValue("pink"))
private var appearanceThemeName by mutableStateOf("classic")
private var Night by mutableStateOf(currentPalette.backgroundTop)
private var BackgroundBottom by mutableStateOf(currentPalette.backgroundBottom)
private var Panel by mutableStateOf(currentPalette.panel)
private var PanelVariant by mutableStateOf(currentPalette.panelVariant)
private var SurfaceDim by mutableStateOf(currentPalette.surfaceDim)
private var SurfaceBright by mutableStateOf(currentPalette.surfaceBright)
private var Violet by mutableStateOf(currentPalette.secondary)
private var AccentColor by mutableStateOf(currentPalette.primary)

private fun applyAccentPalette(name: String) {
    val palette = AccentPalettes[name] ?: AccentPalettes.getValue("pink")
    selectedAccentName = if (name in AccentPalettes) name else "pink"
    currentPalette = palette
    val (primary, secondary) = accentColorsFor(selectedAccentName, appearanceThemeName)
    AccentColor = primary
    Violet = secondary
    Night = palette.backgroundTop
    BackgroundBottom = palette.backgroundBottom
    Panel = palette.panel
    PanelVariant = palette.panelVariant
    SurfaceDim = palette.surfaceDim
    SurfaceBright = palette.surfaceBright
}

private fun applyAppearanceTheme(name: String) {
    appearanceThemeName = when (name) {
        "light" -> "light"
        "graphite" -> "graphite"
        else -> "classic"
    }
    val (primaryAccent, secondaryAccent) = accentColorsFor(selectedAccentName, appearanceThemeName)
    AccentColor = primaryAccent
    Violet = secondaryAccent
    when (appearanceThemeName) {
        "light" -> {
            Night = blendColor(Color(0xFFF8F3ED), primaryAccent, 0.045f)
            BackgroundBottom = blendColor(Color(0xFFE9E5EE), secondaryAccent, 0.065f)
            Panel = blendColor(Color(0xEFFFFFFF), primaryAccent, 0.055f)
            PanelVariant = blendColor(Color(0xFFF0E9EF), secondaryAccent, 0.075f)
            SurfaceDim = blendColor(Color(0xFFF0EAE5), primaryAccent, 0.035f)
            SurfaceBright = blendColor(Color(0xFFFFFCF8), secondaryAccent, 0.035f)
        }
        "graphite" -> {
            Night = blendColor(Color(0xFF17191D), primaryAccent, 0.055f)
            BackgroundBottom = blendColor(Color(0xFF29252D), secondaryAccent, 0.075f)
            Panel = blendColor(Color(0xE625252B), primaryAccent, 0.075f)
            PanelVariant = blendColor(Color(0xFF35323A), secondaryAccent, 0.085f)
            SurfaceDim = blendColor(Color(0xFF202025), primaryAccent, 0.045f)
            SurfaceBright = blendColor(Color(0xFF403A43), secondaryAccent, 0.055f)
        }
        else -> {
            Night = currentPalette.backgroundTop
            BackgroundBottom = currentPalette.backgroundBottom
            Panel = currentPalette.panel
            PanelVariant = currentPalette.panelVariant
            SurfaceDim = currentPalette.surfaceDim
            SurfaceBright = currentPalette.surfaceBright
        }
    }
}

private data class UserEqPreset(
    val gains: List<Float>,
    val frequencies: List<Float>,
    val qValues: List<Float>
)

@OptIn(UnstableApi::class)
class MainActivity : ComponentActivity() {
    private lateinit var repository: LibraryRepository
    private val dao by lazy { AppDatabase.get(this).playlistDao() }
    // Reuse the VK anonymous session and HTTP connection pool while resolving a playlist queue.
    private val vkClient by lazy { VkClient() }
    private val yandexMusicClient by lazy { YandexMusicClient(this) }
    private var importMessage by mutableStateOf<String?>(null)
    private var offlineStorageBytes by mutableLongStateOf(0L)
    private var offlineBatchRunning by mutableStateOf(false)
    private var offlineBatchPlaylistId by mutableStateOf<String?>(null)
    private var offlineBatchProcessed by mutableIntStateOf(0)
    private var offlineBatchTotal by mutableIntStateOf(0)
    private var offlineBatchCurrent by mutableStateOf("")
    private var offlineBatchMessage by mutableStateOf<String?>(null)
    private var offlineBatchJob: Job? = null
    private var selectedPlaylistId by mutableStateOf<String?>(null)
    private var nowPlaying by mutableStateOf("Ничего не воспроизводится")
    private var nowPlayingArtist by mutableStateOf("")
    private var nowPlayingArtworkUri by mutableStateOf<String?>(null)
    private var isPlaying by mutableStateOf(false)
    private var shuffleEnabled by mutableStateOf(false)
    private var repeatEnabled by mutableStateOf(false)
    private var positionMs by mutableLongStateOf(0L)
    private var durationMs by mutableLongStateOf(0L)
    private var volume by mutableStateOf(1f)
    private var playbackSpeed by mutableStateOf(1f)
    private var sleepDeadlineMillis by mutableLongStateOf(0L)
    private var sleepRemainingSeconds by mutableLongStateOf(0L)
    private var sleepAfterTrack by mutableStateOf(false)
    private var eqEnabled by mutableStateOf(true)
    private var eqGains by mutableStateOf(listOf(0f, 0f, 0f, 0f, 0f))
    private var eqPresetName by mutableStateOf<String?>("Плоский")
    private var eqUserPresets by mutableStateOf<Map<String, UserEqPreset>>(emptyMap())
    private var spectrumEnabled by mutableStateOf(false)
    private var spectrumLibraryEnabled by mutableStateOf(false)
    private var spectrumMiniPlayerEnabled by mutableStateOf(false)
    private var spectrumFullPlayerEnabled by mutableStateOf(false)
    private var hapticsEnabled by mutableStateOf(true)
    private var keepScreenAwake by mutableStateOf(false)
    private var coverAnimationEnabled by mutableStateOf(true)
    private var accentColorName by mutableStateOf("pink")
    private var spectrumHistory by mutableStateOf<List<List<Float>>>(emptyList())
    private val audioEffects by lazy { AudioEffectsController() }
    private var spectrumCapture: AudioSpectrumCapture? = null
    private var lastAudioSessionId = 0
    private var yandexConnected by mutableStateOf(false)
    private var spotifyClientId by mutableStateOf("")
    private var spotifyConnected by mutableStateOf(false)
    private var spotifyAuthMessage by mutableStateOf<String?>(null)
    private var spotifyLoginPending by mutableStateOf(false)
    private var appleMusicDeveloperToken by mutableStateOf("")
    private var yandexLoginCode by mutableStateOf<String?>(null)
    private var yandexAuthMessage by mutableStateOf<String?>(null)
    private var yandexLoginPending by mutableStateOf(false)
    private var queueTracks by mutableStateOf<List<TrackEntity>>(emptyList())
    private val listeningHistoryStore by lazy { ListeningHistoryStore(getSharedPreferences("listening-history", MODE_PRIVATE)) }
    private var recentPlayedTracks by mutableStateOf<List<TrackEntity>>(emptyList())
    private var weeklyListeningSeconds by mutableLongStateOf(0L)
    private var weeklyTrackStarts by mutableIntStateOf(0)
    private var showRecentTracks by mutableStateOf(false)
    private var showWeeklyStats by mutableStateOf(false)
    private var activeListeningSessionId: String? = null
    private var activeListeningTrackId: String? = null
    private var lastListeningTickMillis = 0L
    private var queueOriginalTracks by mutableStateOf<List<TrackEntity>>(emptyList())
    private var queueIndex by mutableIntStateOf(0)
    private var queueLoadGeneration = 0L
    private var queueResolving = false
    private var lastPlaybackPersistMillis = 0L
    private val playbackQueueStateStore by lazy {
        PlaybackQueueStateStore(getSharedPreferences("playback-state", MODE_PRIVATE))
    }
    private var appRepeatMode by mutableIntStateOf(Player.REPEAT_MODE_OFF)
    private var controller: MediaController? = null
    private var controllerFuture: ListenableFuture<MediaController>? = null
    private var pendingTrackAudio by mutableStateOf<TrackEntity?>(null)

    private val audioPicker = registerForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNullOrEmpty()) {
            importMessage = "Файлы не выбраны"
        } else {
            lifecycleScope.launch {
                val result = repository.importAudio(uris)
                importMessage = importSummary(result.playlists, result.tracks, result.failures)
            }
        }
    }

    private val trackAudioPicker = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val track = pendingTrackAudio
        pendingTrackAudio = null
        if (uri == null) {
            importMessage = "Локальный аудиофайл не выбран"
        } else if (track != null) {
            lifecycleScope.launch {
                runCatching { repository.linkLocalAudio(track, uri) }
                    .onSuccess { updated ->
                        refreshQueuedTrack(updated)
                        importMessage = "Локальный файл привязан: ${updated.title}"
                    }
                    .onFailure { error ->
                        importMessage = error.message ?: "Не удалось привязать локальный файл."
                    }
            }
        }
    }

    private val spectrumPermission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        if (granted) {
            spectrumEnabled = true
            enableSpectrumCapture()
        } else {
            spectrumEnabled = false
            spectrumLibraryEnabled = false
            spectrumMiniPlayerEnabled = false
            spectrumFullPlayerEnabled = false
            getSharedPreferences("app-preferences", MODE_PRIVATE).edit()
                .putBoolean("spectrum_library_enabled", false)
                .putBoolean("spectrum_mini_enabled", false)
                .putBoolean("spectrum_full_enabled", false)
                .apply()
            spectrumCapture?.stop()
            spectrumCapture = null
            spectrumHistory = emptyList()
            importMessage = "Для FFT-спектра требуется разрешение на анализ аудиосессии."
        }
    }

    private val folderPicker = registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri == null) {
            importMessage = "Папка не выбрана"
        } else {
            runCatching {
                contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            lifecycleScope.launch {
                val result = repository.importFolder(uri)
                importMessage = importSummary(result.playlists, result.tracks, result.failures)
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        lifecycleScope.launch(Dispatchers.IO) { cleanupInstalledUpdateApk(this@MainActivity) }
        repository = LibraryRepository(this, dao)
        yandexConnected = YandexTokenStore.read(this) != null
        spotifyConnected = SpotifyTokenStore.read(this) != null
        spotifyClientId = getSharedPreferences("app-preferences", MODE_PRIVATE).getString("spotify_client_id", "").orEmpty()
        appleMusicDeveloperToken = getSharedPreferences("app-preferences", MODE_PRIVATE).getString("apple_music_developer_token", "").orEmpty()
        loadEqualizerSettings()
        getSharedPreferences("app-preferences", MODE_PRIVATE).also { prefs ->
            hapticsEnabled = prefs.getBoolean("haptics_enabled", true)
            val listeningDisplay = ListeningHistoryDisplayPreferences.read(prefs)
            showRecentTracks = listeningDisplay.showRecentTracks
            showWeeklyStats = listeningDisplay.showWeeklyStats
            val legacySpectrumEnabled = prefs.getBoolean("spectrum_enabled", false)
            spectrumLibraryEnabled = prefs.getBoolean("spectrum_library_enabled", legacySpectrumEnabled)
            spectrumMiniPlayerEnabled = prefs.getBoolean("spectrum_mini_enabled", legacySpectrumEnabled)
            spectrumFullPlayerEnabled = prefs.getBoolean("spectrum_full_enabled", legacySpectrumEnabled)
            spectrumEnabled = spectrumLibraryEnabled || spectrumMiniPlayerEnabled || spectrumFullPlayerEnabled
            keepScreenAwake = prefs.getBoolean("keep_screen_awake", false)
            coverAnimationEnabled = prefs.getBoolean("cover_animation_enabled", true)
            accentColorName = prefs.getString("accent_color", "pink")?.takeIf { it in AccentPalettes } ?: "pink"
            applyAccentPalette(accentColorName)
            val appearance = prefs.getString("appearance_theme", "classic").orEmpty()
            applyAppearanceTheme(appearance)
        }
        lifecycleScope.launch { offlineStorageBytes = repository.offlineStorageUsageBytes() }
        refreshListeningHistory()
        connectPlayback()
        handleSpotifyCallback(intent?.data)
        setContent {
            PlaylistPlayerApp(
                playlists = dao.observePlaylists(),
                tracks = if (selectedPlaylistId == null) dao.observeAllTracks() else dao.observeTracks(selectedPlaylistId.orEmpty()),
                favoriteTracks = dao.observeTracks(LibraryIds.FAVORITES),
                selectedPlaylistId = selectedPlaylistId,
                importMessage = importMessage,
                offlineStorageBytes = offlineStorageBytes,
                spectrumLibraryEnabled = spectrumLibraryEnabled,
                spectrumMiniPlayerEnabled = spectrumMiniPlayerEnabled,
                spectrumFullPlayerEnabled = spectrumFullPlayerEnabled,
                spectrumHistory = spectrumHistory,
                hapticsEnabled = hapticsEnabled,
                keepScreenAwake = keepScreenAwake,
                showRecentTracks = showRecentTracks,
                showWeeklyStats = showWeeklyStats,
                coverAnimationEnabled = coverAnimationEnabled,
                accentColorName = accentColorName,
                appearanceThemeName = appearanceThemeName,
                onAppearanceThemeChange = { name ->
                    applyAppearanceTheme(name)
                    getSharedPreferences("app-preferences", MODE_PRIVATE).edit().putString("appearance_theme", appearanceThemeName).apply()
                },
                onAccentColorChange = { name ->
                    if (name in AccentPalettes) {
                        accentColorName = name
                        applyAccentPalette(name)
                        applyAppearanceTheme(appearanceThemeName)
                        getSharedPreferences("app-preferences", MODE_PRIVATE).edit().putString("accent_color", name).apply()
                    }
                },
                onCoverAnimationChange = { enabled ->
                    coverAnimationEnabled = enabled
                    getSharedPreferences("app-preferences", MODE_PRIVATE).edit().putBoolean("cover_animation_enabled", enabled).apply()
                },
                onHapticsChange = { enabled ->
                    hapticsEnabled = enabled
                    getSharedPreferences("app-preferences", MODE_PRIVATE).edit().putBoolean("haptics_enabled", enabled).apply()
                    if (enabled) window.decorView.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                },
                onKeepScreenAwakeChange = { enabled ->
                    keepScreenAwake = enabled
                    getSharedPreferences("app-preferences", MODE_PRIVATE).edit().putBoolean("keep_screen_awake", enabled).apply()
                    updateKeepScreenAwake()
                },
                onShowRecentTracksChange = { enabled ->
                    showRecentTracks = enabled
                    ListeningHistoryDisplayPreferences.write(
                        getSharedPreferences("app-preferences", MODE_PRIVATE),
                        ListeningHistoryDisplaySettings(showRecentTracks = enabled, showWeeklyStats = showWeeklyStats)
                    )
                },
                onShowWeeklyStatsChange = { enabled ->
                    showWeeklyStats = enabled
                    ListeningHistoryDisplayPreferences.write(
                        getSharedPreferences("app-preferences", MODE_PRIVATE),
                        ListeningHistoryDisplaySettings(showRecentTracks = showRecentTracks, showWeeklyStats = enabled)
                    )
                },
                offlineBatchRunning = offlineBatchRunning,
                offlineBatchPlaylistId = offlineBatchPlaylistId,
                offlineBatchProcessed = offlineBatchProcessed,
                offlineBatchTotal = offlineBatchTotal,
                offlineBatchCurrent = offlineBatchCurrent,
                offlineBatchMessage = offlineBatchMessage,
                nowPlaying = nowPlaying,
                nowPlayingArtist = nowPlayingArtist,
                nowPlayingArtworkUri = nowPlayingArtworkUri,
                isPlaying = isPlaying,
                shuffleEnabled = shuffleEnabled,
                repeatEnabled = repeatEnabled,
                positionMs = positionMs,
                durationMs = durationMs,
                volume = volume,
                playbackSpeed = playbackSpeed,
                queueTracks = queueTracks,
                queueIndex = queueIndex,
                recentPlayedTracks = recentPlayedTracks,
                weeklyListeningSeconds = weeklyListeningSeconds,
                weeklyTrackStarts = weeklyTrackStarts,
                yandexConnected = yandexConnected,
                spotifyClientId = spotifyClientId,
                spotifyConnected = spotifyConnected,
                spotifyAuthMessage = spotifyAuthMessage,
                spotifyLoginPending = spotifyLoginPending,
                onSpotifyClientIdChange = { value ->
                    spotifyClientId = value.trim()
                    getSharedPreferences("app-preferences", MODE_PRIVATE).edit().putString("spotify_client_id", spotifyClientId).apply()
                },
                onSpotifySignIn = {
                    if (!spotifyLoginPending) {
                        runCatching {
                            val authUrl = SpotifyOAuthClient().begin(this@MainActivity, spotifyClientId)
                            spotifyLoginPending = true
                            spotifyAuthMessage = "Ожидаю подтверждение входа в Spotify…"
                            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(authUrl)))
                        }.onFailure { error ->
                            spotifyLoginPending = false
                            spotifyAuthMessage = error.message ?: "Не удалось начать вход Spotify."
                        }
                    }
                },
                onSpotifyDisconnect = {
                    SpotifyTokenStore.clear(this@MainActivity)
                    spotifyConnected = false
                    spotifyAuthMessage = "Аккаунт Spotify отключён."
                },
                onImportSpotifyAccount = {
                    lifecycleScope.launch {
                        spotifyAuthMessage = "Загружаю плейлисты и сохранённые треки Spotify…"
                        runCatching { repository.importSpotifyAccount(spotifyClientId) }
                            .onSuccess { result ->
                                val summary = "Импортировано плейлистов: ${result.playlists}, треков: ${result.tracks}" +
                                    if (result.failures.isNotEmpty()) ". Ошибок: ${result.failures.size} · ${result.failures.take(3).joinToString("; ")}" else ""
                                spotifyAuthMessage = summary
                                importMessage = summary
                            }
                            .onFailure { error ->
                                spotifyAuthMessage = error.message ?: "Не удалось импортировать медиатеку Spotify."
                            }
                    }
                },
                yandexLoginCode = yandexLoginCode,
                yandexAuthMessage = yandexAuthMessage,
                yandexLoginPending = yandexLoginPending,
                appleMusicDeveloperToken = appleMusicDeveloperToken,
                onAppleMusicDeveloperTokenChange = { token ->
                    appleMusicDeveloperToken = token
                    getSharedPreferences("app-preferences", MODE_PRIVATE).edit().putString("apple_music_developer_token", token.trim()).apply()
                },
                onYandexSignIn = {
                    if (!yandexLoginPending) lifecycleScope.launch {
                        yandexLoginPending = true
                        yandexAuthMessage = "Запрашиваю код входа…"
                        yandexLoginCode = null
                        runCatching {
                            val device = YandexOAuthClient().requestDeviceAuthorization()
                            yandexLoginCode = device.userCode
                            (getSystemService(CLIPBOARD_SERVICE) as android.content.ClipboardManager).setPrimaryClip(
                                android.content.ClipData.newPlainText("Код подтверждения Яндекс", device.userCode)
                            )
                            yandexAuthMessage = "Открой страницу Яндекса и подтверди вход. Приложение проверит авторизацию автоматически."
                            runCatching {
                                startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(device.verificationUrl)))
                            }
                            YandexOAuthClient().awaitAuthorization(device)
                        }.onSuccess { tokens ->
                            YandexTokenStore.save(this@MainActivity, tokens.accessToken, tokens.refreshToken, ((tokens.expiresAtMillis - System.currentTimeMillis()) / 1000L).coerceAtLeast(0L))
                            yandexConnected = true
                            yandexLoginCode = null
                            yandexAuthMessage = "Аккаунт Яндекс ID подключён."
                        }.onFailure { error ->
                            yandexAuthMessage = error.message ?: "Не удалось подключить Яндекс ID."
                        }
                        yandexLoginPending = false
                    }
                },
                onYandexDisconnect = {
                    YandexTokenStore.clear(this)
                    yandexConnected = false
                    yandexLoginCode = null
                    yandexAuthMessage = "Аккаунт Яндекс ID отключён."
                },
                onImportYandexAccount = {
                    lifecycleScope.launch {
                        importMessage = "Загружаю плейлисты аккаунта Яндекс Музыки…"
                        runCatching { repository.importYandexAccountPlaylists() }
                            .onSuccess { result ->
                                val summary = "Импортировано плейлистов: ${result.playlists}, треков: ${result.tracks}" +
                                    if (result.failures.isNotEmpty()) ". Ошибок: ${result.failures.size}" else ""
                                importMessage = summary
                                yandexAuthMessage = summary
                            }
                            .onFailure { error -> importMessage = error.message ?: "Не удалось получить плейлисты аккаунта." }
                    }
                },
                onOpenPlaylist = { selectedPlaylistId = it },
                onSharePlaylist = { title, tracks ->
                    val shareText = buildString {
                        appendLine(title)
                        appendLine()
                        tracks.sortedBy { it.sortOrder }.forEachIndexed { index, track ->
                            appendLine("${index + 1}. ${track.artist} — ${track.title}")
                        }
                    }.trim()
                    val sendIntent = Intent(Intent.ACTION_SEND).apply {
                        type = "text/plain"
                        putExtra(Intent.EXTRA_SUBJECT, title)
                        putExtra(Intent.EXTRA_TEXT, shareText)
                    }
                    startActivity(Intent.createChooser(sendIntent, "Поделиться плейлистом"))
                },
                onCreatePlaylist = { title ->
                    lifecycleScope.launch {
                        dao.upsertPlaylist(PlaylistEntity(UUID.randomUUID().toString(), title.trim().ifBlank { "Новый плейлист" }))
                    }
                },
                onRenamePlaylist = { id, title ->
                    lifecycleScope.launch {
                        dao.getPlaylist(id)?.let { dao.upsertPlaylist(it.copy(title = title.trim())) }
                    }
                },
                onPinPlaylist = { id, pinned ->
                    lifecycleScope.launch {
                        dao.getPlaylist(id)?.let { dao.upsertPlaylist(it.copy(isPinned = pinned)) }
                        dao.getAllPlaylists().filter { it.id != LibraryIds.FAVORITES }
                            .forEachIndexed { index, playlist -> dao.updatePlaylistOrder(playlist.id, index) }
                    }
                },
                onMovePlaylist = { id, offset ->
                    lifecycleScope.launch {
                        val ordered = dao.getAllPlaylists().filter { it.id != LibraryIds.FAVORITES }.toMutableList()
                        val source = ordered.indexOfFirst { it.id == id }
                        val destination = source + offset
                        if (source >= 0 && destination in ordered.indices &&
                            ordered[source].isPinned == ordered[destination].isPinned
                        ) {
                            val item = ordered.removeAt(source)
                            ordered.add(destination, item)
                            ordered.forEachIndexed { index, playlist -> dao.updatePlaylistOrder(playlist.id, index) }
                        }
                    }
                },
                onDeletePlaylist = { id ->
                    lifecycleScope.launch {
                        offlineBatchJob?.cancel()
                        repository.deletePlaylist(id)
                        offlineStorageBytes = repository.offlineStorageUsageBytes()
                        if (selectedPlaylistId == id) selectedPlaylistId = null
                    }
                },
                onDownloadPlaylist = { id ->
                    offlineBatchJob?.cancel()
                    offlineBatchJob = lifecycleScope.launch {
                        offlineBatchRunning = true
                        importMessage = null
                        try {
                            offlineBatchPlaylistId = id
                            offlineBatchProcessed = 0
                            offlineBatchTotal = dao.getTracks(id).count {
                                it.source in setOf(TrackSource.VK, TrackSource.YANDEX) &&
                                    !it.offlineDownload && it.localUri.isNullOrBlank()
                            }
                            offlineBatchCurrent = ""
                            offlineBatchMessage = null
                            val result = repository.downloadPlaylistOffline(id) { done, total, title ->
                                runOnUiThread {
                                    offlineBatchProcessed = done
                                    offlineBatchTotal = total
                                    offlineBatchCurrent = title
                                }
                            }
                            offlineBatchMessage = "Скачано: ${result.downloaded}" +
                                if (result.failures.isNotEmpty()) " · ошибок: ${result.failures.size}" else ""
                        } catch (cancelled: CancellationException) {
                            offlineBatchMessage = "Загрузка отменена."
                        } catch (error: Exception) {
                            offlineBatchMessage = error.message ?: "Не удалось скачать плейлист."
                        } finally {
                            offlineBatchRunning = false
                            offlineBatchCurrent = ""
                            offlineBatchJob = null
                            withContext(NonCancellable) {
                                offlineStorageBytes = repository.offlineStorageUsageBytes()
                            }
                        }
                    }
                },
                onCancelOfflineDownload = { offlineBatchJob?.cancel() },
                onClearPlaylistOffline = { id ->
                    lifecycleScope.launch {
                        if (offlineBatchPlaylistId == id && offlineBatchRunning) {
                            offlineBatchJob?.cancel()
                            offlineBatchJob?.join()
                        }
                        val removed = repository.clearPlaylistOfflineDownloads(id)
                        offlineStorageBytes = repository.offlineStorageUsageBytes()
                        importMessage = "Удалено офлайн-копий из плейлиста: $removed"
                    }
                },
                onClearOfflineDownloads = {
                    lifecycleScope.launch {
                        val removed = repository.clearOfflineDownloads()
                        offlineStorageBytes = repository.offlineStorageUsageBytes()
                        importMessage = "Удалено офлайн-копий: $removed"
                    }
                },
                sleepRemainingSeconds = sleepRemainingSeconds,
                sleepAfterTrack = sleepAfterTrack,
                eqEnabled = eqEnabled,
                eqGains = eqGains,
                eqPresetName = eqPresetName,
                eqUserPresets = eqUserPresets,
                onEqEnabledChange = { enabled ->
                    eqEnabled = enabled
                    audioEffects.setEnabled(enabled)
                    persistEqualizerSettings()
                },
                onEqGainChange = { band, gain ->
                    if (band in 0..4) {
                        eqGains = eqGains.toMutableList().also { it[band] = gain.coerceIn(-12f, 12f) }
                        eqPresetName = null
                        audioEffects.apply(eqGains)
                        persistEqualizerSettings()
                    }
                },
                onResetEq = {
                    eqGains = List(5) { 0f }
                    eqPresetName = "Плоский"
                    val defaults = listOf(60f, 230f, 910f, 3600f, 14000f)
                    val qDefaults = List(5) { 1f }
                    getSharedPreferences("audio-effects", MODE_PRIVATE).edit()
                        .putString("frequencies", defaults.joinToString(","))
                        .putString("q_values", qDefaults.joinToString(","))
                        .apply()
                    audioEffects.apply(eqGains)
                    audioEffects.setCurve(defaults, qDefaults)
                    persistEqualizerSettings()
                },
                onApplyEqPreset = { name ->
                    val userPreset = eqUserPresets[name]
                    val gains = AudioEffectsController.presets[name] ?: userPreset?.gains
                    if (gains != null) {
                        val frequencies = userPreset?.frequencies ?: listOf(60f, 230f, 910f, 3600f, 14000f)
                        val qValues = userPreset?.qValues ?: List(5) { 1f }
                        eqGains = gains
                        eqPresetName = name
                        audioEffects.apply(eqGains)
                        audioEffects.setCurve(frequencies, qValues)
                        getSharedPreferences("audio-effects", MODE_PRIVATE).edit()
                            .putString("frequencies", frequencies.joinToString(","))
                            .putString("q_values", qValues.joinToString(","))
                            .apply()
                        persistEqualizerSettings()
                    }
                },
                onSaveEqPreset = { rawName ->
                    val name = rawName.trim().take(32)
                    if (name.isNotBlank() && name !in AudioEffectsController.presets) {
                        val prefs = getSharedPreferences("audio-effects", MODE_PRIVATE)
                        val frequencies = prefs.getString("frequencies", "60,230,910,3600,14000").orEmpty()
                            .split(",").mapNotNull { it.toFloatOrNull() }.take(5)
                            .let { if (it.size == 5) it else listOf(60f, 230f, 910f, 3600f, 14000f) }
                        val qValues = prefs.getString("q_values", "1,1,1,1,1").orEmpty()
                            .split(",").mapNotNull { it.toFloatOrNull() }.take(5)
                            .let { if (it.size == 5) it else List(5) { 1f } }
                        eqUserPresets = eqUserPresets + (name to UserEqPreset(eqGains.toList(), frequencies, qValues))
                        eqPresetName = name
                        persistUserPresets()
                        persistEqualizerSettings()
                    }
                },
                onDeleteEqPreset = { name ->
                    eqUserPresets = eqUserPresets - name
                    if (eqPresetName == name) eqPresetName = null
                    persistUserPresets()
                    persistEqualizerSettings()
                },
                onSpectrumLibraryToggle = { enabled -> updateSpectrumSurface("library", enabled) },
                onSpectrumMiniPlayerToggle = { enabled -> updateSpectrumSurface("mini", enabled) },
                onSpectrumFullPlayerToggle = { enabled -> updateSpectrumSurface("full", enabled) },
                onEqualizerVisibilityChange = { visible ->
                    requestSpectrumCapture(if (visible) true else spectrumLibraryEnabled || spectrumMiniPlayerEnabled || spectrumFullPlayerEnabled)
                },
                onSetSleepTimer = { minutes ->
                    sleepAfterTrack = false
                    if (minutes == null) {
                        sleepDeadlineMillis = 0L
                        sleepRemainingSeconds = 0L
                        importMessage = "Таймер сна отключён"
                    } else {
                        sleepDeadlineMillis = System.currentTimeMillis() + minutes * 60_000L
                        sleepRemainingSeconds = minutes * 60L
                        importMessage = "Плеер остановится через $minutes мин."
                    }
                },
                onSleepAfterTrack = {
                    sleepDeadlineMillis = 0L
                    sleepRemainingSeconds = 0L
                    sleepAfterTrack = true
                    importMessage = "Плеер остановится после текущего трека"
                },
                onDeleteTrack = { id -> lifecycleScope.launch { repository.deleteTrack(id) } },
                onDownloadTrack = { track ->
                    lifecycleScope.launch {
                        importMessage = "Подготовка загрузки: ${track.title}"
                        runCatching {
                            repository.downloadOffline(track) { received, total ->
                                if (total > 0L && received % (1024L * 1024L) < 64L * 1024L) {
                                    runOnUiThread {
                                        importMessage = "Скачивается ${track.title}: ${(received * 100 / total).toInt()}%"
                                    }
                                }
                            }
                        }.onSuccess {
                            importMessage = "Трек сохранён офлайн: ${track.title}"
                        }.onFailure { error ->
                            importMessage = error.message ?: "Не удалось скачать трек."
                        }
                        offlineStorageBytes = repository.offlineStorageUsageBytes()
                    }
                },
                onRemoveOffline = { track ->
                    lifecycleScope.launch {
                        runCatching { repository.removeOffline(track) }
                            .onSuccess { importMessage = "Офлайн-копия удалена: ${track.title}"; offlineStorageBytes = repository.offlineStorageUsageBytes() }
                            .onFailure { error -> importMessage = error.message ?: "Не удалось удалить файл." }
                    }
                },
                onToggleFavorite = { track -> lifecycleScope.launch { repository.toggleFavorite(track) } },
                onEditTrack = { track, title, artist ->
                    lifecycleScope.launch {
                        dao.upsertTracks(listOf(track.copy(title = title.trim(), artist = artist.trim())))
                    }
                },
                onTransferTracks = { selectedTracks, targetId, move ->
                    lifecycleScope.launch {
                        repository.transferTracks(selectedTracks, targetId, move)
                        importMessage = if (move) "Перемещено треков: ${selectedTracks.size}" else "Скопировано треков: ${selectedTracks.size}"
                    }
                },
                onReorderTrack = { track, direction ->
                    lifecycleScope.launch {
                        val playlistId = selectedPlaylistId ?: return@launch
                        val ordered = dao.getTracks(playlistId).sortedBy { it.sortOrder }.toMutableList()
                        val index = ordered.indexOfFirst { it.id == track.id }
                        val target = index + direction
                        if (index >= 0 && target in ordered.indices) {
                            val item = ordered.removeAt(index)
                            ordered.add(target, item)
                            dao.upsertTracks(ordered.mapIndexed { order, entry -> entry.copy(sortOrder = order) })
                        }
                    }
                },
                onPlayNext = { track ->
                    if (queueTracks.isEmpty()) {
                        playQueue(listOf(track), 0)
                    } else {
                        val insertAt = (queueIndex + 1).coerceIn(0, queueTracks.size)
                        val queuedCopy = track.copy(id = UUID.randomUUID().toString())
                        queueTracks = queueTracks.toMutableList().apply { add(insertAt, queuedCopy) }
                        if (!shuffleEnabled) queueOriginalTracks = queueTracks
                        else {
                            val currentId = queueTracks.getOrNull(queueIndex)?.id
                            val originalIndex = queueOriginalTracks.indexOfFirst { it.id == currentId }
                            val originalInsert = (originalIndex + 1).coerceIn(0, queueOriginalTracks.size)
                            queueOriginalTracks = queueOriginalTracks.toMutableList().apply { add(originalInsert, queuedCopy) }
                        }
                        controller?.let(::persistPlaybackState)
                        importMessage = "Добавлено следующим: ${track.title}"
                    }
                },
                onMoveQueueItem = { from, to ->
                    if (from in queueTracks.indices && to in queueTracks.indices && from != to) {
                        val currentId = queueTracks.getOrNull(queueIndex)?.id
                        queueTracks = queueTracks.toMutableList().apply { add(to, removeAt(from)) }
                        queueIndex = queueTracks.indexOfFirst { it.id == currentId }.coerceAtLeast(0)
                        if (!shuffleEnabled) queueOriginalTracks = queueTracks
                        controller?.let(::persistPlaybackState)
                    }
                },
                onBackToLibrary = { selectedPlaylistId = null },
                onPickAudio = { audioPicker.launch(arrayOf("audio/*")) },
                onLinkVkAudio = { track, url ->
                    lifecycleScope.launch {
                        importMessage = "Получаю аудио VK…"
                        runCatching { repository.linkVkAudio(track, url) }
                            .onSuccess { updated ->
                                refreshQueuedTrack(updated)
                                importMessage = "Аудио VK привязано: ${updated.title}"
                            }
                            .onFailure { error ->
                                importMessage = error.message ?: "Не удалось привязать аудио VK."
                            }
                    }
                },
                onPickTrackAudio = { track ->
                    pendingTrackAudio = track
                    trackAudioPicker.launch(arrayOf("audio/*"))
                },
                onUnlinkLocalAudio = { track ->
                    lifecycleScope.launch {
                        runCatching { repository.unlinkLocalAudio(track) }
                            .onSuccess { updated ->
                                refreshQueuedTrack(updated)
                                importMessage = "Локальный файл отвязан: ${updated.title}"
                            }
                            .onFailure { error ->
                                importMessage = error.message ?: "Не удалось отвязать локальный файл."
                            }
                    }
                },
                onPickFolder = { folderPicker.launch(null) },
                onImportLink = { url ->
                    lifecycleScope.launch {
                        val vk = VkClient()
                        val isVk = repository.isVkPlaylistLink(url) || repository.isVkTrackLink(url)
                        val vkLinkWithoutKey = vk.isPlaylistLinkWithoutAccessKey(url)
                        val isAppleMusic = AppleMusicClient(appleMusicDeveloperToken).parseLink(url) != null
                        importMessage = when {
                            vkLinkWithoutKey -> "Предупреждение: ссылка VK без ключа доступа. Пробую импортировать…"
                            isVk -> "Импортирую данные VK…"
                            isAppleMusic -> "Импортирую данные Apple Music…"
                            else -> "Импортирую ссылку Яндекс Музыки…"
                        }
                        runCatching {
                            when { isVk -> repository.importVkLink(url); isAppleMusic -> repository.importAppleMusicLink(url, appleMusicDeveloperToken); else -> repository.importYandexLink(url) }
                        }
                            .onSuccess { result ->
                                importMessage = (if (vkLinkWithoutKey) "Предупреждение: ссылка VK без ключа доступа. " else "") +
                                    "Импортировано треков: ${result.tracks}" +
                                    if (result.failures.isNotEmpty()) ". ${result.failures.joinToString("; ")}" else ""
                            }
                            .onFailure { error ->
                                importMessage = (if (vkLinkWithoutKey) "Ссылка VK без ключа доступа. Используй «Поделиться» → «Поделиться через…» → «Копировать». " else "") +
                                    (error.message ?: "Не удалось импортировать плейлист.")
                            }
                    }
                },
                onRefreshPlaylist = { id ->
                    lifecycleScope.launch {
                        val playlist = dao.getPlaylist(id)
                        val sourceUrl = playlist?.sourceUrl
                        if (sourceUrl.isNullOrBlank()) {
                            importMessage = "У этого плейлиста нет удалённого источника."
                        } else {
                            importMessage = "Обновляю плейлист…"
                            val isVk = repository.isVkPlaylistLink(sourceUrl)
                            val isAppleMusic = AppleMusicClient(appleMusicDeveloperToken).parseLink(sourceUrl)?.isPlaylist == true
                            val isYandexMusic = sourceUrl.contains("music.yandex", ignoreCase = true) ||
                                sourceUrl.contains("yandex.ru", ignoreCase = true)
                            runCatching {
                                when {
                                    isVk -> repository.importVkLink(sourceUrl)
                                    isAppleMusic -> repository.importAppleMusicLink(sourceUrl, appleMusicDeveloperToken)
                                    isYandexMusic -> repository.importYandexPlaylist(sourceUrl)
                                    else -> throw IllegalStateException("Обновление доступно только для плейлистов VK, Яндекс Музыки и Apple Music.")
                                }
                            }
                                .onSuccess { result -> importMessage = "Плейлист обновлён · новых треков: ${result.tracks}" }
                                .onFailure { error -> importMessage = error.message ?: "Не удалось обновить плейлист." }
                        }
                    }
                },
                onToggleRemoveMissing = { id, enabled ->
                    lifecycleScope.launch {
                        dao.getPlaylist(id)?.let { dao.upsertPlaylist(it.copy(removeMissingOnSync = enabled)) }
                    }
                },
                onPlayTrack = { list, index -> playQueue(list, index) },
                onPlayAllTracks = { list, shuffle -> playQueue(list, 0, shuffle) },
                onTogglePlayback = { togglePlayback() },
                onPrevious = { skipToPrevious() },
                onNext = { skipToNext() },
                onToggleShuffle = {
                    val current = queueTracks.getOrNull(queueIndex)
                    if (!shuffleEnabled) {
                        queueOriginalTracks = queueTracks
                        queueTracks = if (current != null) listOf(current) + queueTracks.filterIndexed { index, _ -> index != queueIndex }.shuffled() else queueTracks.shuffled()
                        queueIndex = 0
                        shuffleEnabled = true
                    } else {
                        val currentId = current?.id
                        queueTracks = queueOriginalTracks
                        queueIndex = queueTracks.indexOfFirst { it.id == currentId }.coerceAtLeast(0)
                        shuffleEnabled = false
                    }
                    controller?.let(::persistPlaybackState)
                },
                onToggleRepeat = {
                    appRepeatMode = if (appRepeatMode == Player.REPEAT_MODE_OFF) Player.REPEAT_MODE_ALL else Player.REPEAT_MODE_OFF
                    repeatEnabled = appRepeatMode != Player.REPEAT_MODE_OFF
                    controller?.let(::persistPlaybackState)
                },
                onSeek = { value -> controller?.seekTo(value) },
                onVolumeChange = { value ->
                    volume = value.coerceIn(0f, 1f)
                    controller?.volume = volume
                },
                onSpeedChange = {
                    playbackSpeed = when (playbackSpeed) {
                        0.5f -> 0.75f
                        0.75f -> 1f
                        1f -> 1.25f
                        1.25f -> 1.5f
                        1.5f -> 2f
                        else -> 0.5f
                    }
                    controller?.setPlaybackParameters(PlaybackParameters(playbackSpeed, 1f))
                },
                onSelectQueueItem = { index -> startQueueTrack(queueTracks, index) },
                onRemoveQueueItem = { index ->
                    if (index in queueTracks.indices) {
                        val wasCurrent = index == queueIndex
                        val removedId = queueTracks[index].id
                        val updated = queueTracks.filterIndexed { itemIndex, _ -> itemIndex != index }
                        queueTracks = updated
                        queueOriginalTracks = queueOriginalTracks.filterNot { it.id == removedId }
                        if (updated.isEmpty()) {
                            ++queueLoadGeneration
                            queueResolving = false
                            controller?.stop()
                            queueIndex = 0
                        } else if (wasCurrent) {
                            playQueue(updated, index.coerceAtMost(updated.lastIndex))
                        } else if (index < queueIndex) {
                            queueIndex -= 1
                        }
                        controller?.let(::persistPlaybackState)
                    }
                },
                onClearUpcomingQueue = {
                    if (queueIndex in queueTracks.indices && queueIndex < queueTracks.lastIndex) {
                        val wasResolving = queueResolving
                        val trimmed = clearUpcomingTracks(queueTracks, queueIndex, queueOriginalTracks) { it.id }
                        queueTracks = trimmed.tracks
                        queueOriginalTracks = trimmed.originalTracks
                        queueIndex = trimmed.currentIndex
                        if (wasResolving) startQueueTrack(queueTracks, queueIndex)
                        controller?.let(::persistPlaybackState)
                        importMessage = "Будущие треки удалены из очереди"
                    }
                }
            )
        }
    }

    private fun handleSpotifyCallback(callback: Uri?) {
        if (callback?.scheme != "ru.pohib.playlistplayer" || callback.host != "spotify-callback") return
        val clientId = getSharedPreferences("app-preferences", MODE_PRIVATE).getString("spotify_client_id", "").orEmpty()
        spotifyLoginPending = true
        lifecycleScope.launch(Dispatchers.IO) {
            val result = runCatching { SpotifyOAuthClient().complete(this@MainActivity, clientId, callback) }
            withContext(Dispatchers.Main) {
                result.onSuccess {
                    spotifyConnected = true
                    spotifyAuthMessage = "Аккаунт Spotify подключён."
                }.onFailure { error ->
                    spotifyConnected = false
                    spotifyAuthMessage = error.message ?: "Не удалось завершить вход Spotify."
                }
                spotifyLoginPending = false
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleSpotifyCallback(intent.data)
    }

    private fun connectPlayback() {
        val token = SessionToken(this, android.content.ComponentName(this, PlaybackService::class.java))
        controllerFuture = MediaController.Builder(this, token).buildAsync().also { future ->
            future.addListener({
                runCatching {
                    controller = future.get().also { player ->
                        player.addListener(object : Player.Listener {
                            override fun onIsPlayingChanged(playing: Boolean) {
                                isPlaying = playing
                                updateKeepScreenAwake()
                                if (playing) queueTracks.getOrNull(queueIndex)?.let(::ensureListeningSession)
                                else lastListeningTickMillis = 0L
                            }
                            override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
                                if (!player.isPlaying) return
                                val trackId = mediaItem?.mediaId ?: return
                                queueTracks.firstOrNull { it.id == trackId }?.let(::ensureListeningSession)
                            }
                            override fun onShuffleModeEnabledChanged(enabled: Boolean) { shuffleEnabled = enabled }
                            override fun onPlaybackStateChanged(playbackState: Int) {
                                if (playbackState == Player.STATE_ENDED) {
                                    if (sleepAfterTrack) {
                                        sleepAfterTrack = false
                                        player.pause()
                                        player.seekTo(0L)
                                        importMessage = "Таймер сна: воспроизведение остановлено после трека"
                                    } else if (player.repeatMode == Player.REPEAT_MODE_ONE) {
                                        player.seekTo(0L)
                                        player.play()
                                    } else {
                                        advanceQueueAutomatically()
                                    }
                                }
                            }
                            override fun onMediaMetadataChanged(metadata: MediaMetadata) {
                                nowPlaying = metadata.title?.toString() ?: "Без названия"
                                nowPlayingArtist = metadata.artist?.toString().orEmpty()
                                nowPlayingArtworkUri = metadata.artworkUri?.toString()
                            }
                        })
                        lifecycleScope.launch {
                            restorePlaybackState(player)
                            while (isActive) {
                                val sessionId = PlaybackService.currentAudioSessionId
                                if (sessionId > 0 && sessionId != lastAudioSessionId) {
                                    lastAudioSessionId = sessionId
                                    audioEffects.attach(sessionId)
                                    audioEffects.setEnabled(eqEnabled)
                                    audioEffects.apply(eqGains)
                                    if (spectrumEnabled) enableSpectrumCapture()
                                }
                                controller?.let { activePlayer ->
                                    positionMs = activePlayer.currentPosition.coerceAtLeast(0L)
                                    durationMs = activePlayer.duration.takeIf { it > 0L } ?: 0L
                                    val persistNow = System.currentTimeMillis()
                                    if (persistNow - lastPlaybackPersistMillis >= 2_000L) {
                                        persistPlaybackState(activePlayer)
                                        lastPlaybackPersistMillis = persistNow
                                    }
                                    if (activePlayer.isPlaying) {
                                        activePlayer.currentMediaItem?.mediaId?.let { currentId ->
                                            queueTracks.firstOrNull { it.id == currentId }?.let(::ensureListeningSession)
                                        }
                                        val now = System.currentTimeMillis()
                                        if (lastListeningTickMillis == 0L) lastListeningTickMillis = now
                                        val elapsedSeconds = ((now - lastListeningTickMillis) / 1_000L).coerceAtLeast(0L)
                                        if (elapsedSeconds > 0L) {
                                            activeListeningSessionId?.let { sessionId ->
                                                listeningHistoryStore.addListeningSeconds(sessionId, elapsedSeconds)
                                                refreshListeningHistory(now)
                                            }
                                            lastListeningTickMillis += elapsedSeconds * 1_000L
                                        }
                                    } else {
                                        lastListeningTickMillis = 0L
                                    }
                                    if (sleepDeadlineMillis > 0L) {
                                        val remaining = ((sleepDeadlineMillis - System.currentTimeMillis()) / 1000L).coerceAtLeast(0L)
                                        sleepRemainingSeconds = remaining
                                        if (remaining == 0L) {
                                            sleepDeadlineMillis = 0L
                                            activePlayer.pause()
                                            importMessage = "Таймер сна: воспроизведение остановлено"
                                        }
                                    }
                                }
                                delay(400)
                            }
                        }
                        player.currentMediaItem?.mediaMetadata?.let {
                            nowPlaying = it.title?.toString() ?: nowPlaying
                            nowPlayingArtist = it.artist?.toString().orEmpty()
                            nowPlayingArtworkUri = it.artworkUri?.toString()
                        }
                    }
                }.onFailure { importMessage = "Не удалось запустить плеер: ${it.localizedMessage}" }
            }, mainExecutor)
        }
    }

    private fun ensureListeningSession(track: TrackEntity) {
        if (activeListeningTrackId == track.id && activeListeningSessionId != null) return
        activeListeningTrackId = track.id
        activeListeningSessionId = listeningHistoryStore.startSession(track)
        lastListeningTickMillis = if (isPlaying) System.currentTimeMillis() else 0L
        refreshListeningHistory()
    }

    private fun refreshListeningHistory(now: Long = System.currentTimeMillis()) {
        recentPlayedTracks = listeningHistoryStore.recentTracks(8)
        val summary = listeningHistoryStore.summary(now)
        weeklyListeningSeconds = summary.listenedSeconds
        weeklyTrackStarts = summary.trackStarts
    }

    private fun persistPlaybackState(player: MediaController) {
        if (queueTracks.isEmpty() || queueIndex !in queueTracks.indices) {
            // An empty queue is a real state, not "nothing to save". Keeping an old
            // snapshot here would resurrect tracks after a force-stop/relaunch.
            playbackQueueStateStore.clear()
            return
        }
        val currentTrackId = queueTracks[queueIndex].id
        val position = if (player.currentMediaItem?.mediaId == currentTrackId) {
            player.currentPosition.coerceAtLeast(0L)
        } else {
            // The logical queue has advanced but the new source is still resolving.
            0L
        }
        val state = PlaybackQueueState(
            trackIds = queueTracks.map { it.id },
            originalTrackIds = queueOriginalTracks.map { it.id },
            currentIndex = queueIndex,
            positionMs = position,
            shuffleEnabled = shuffleEnabled,
            repeatMode = appRepeatMode,
            playbackSpeed = player.playbackParameters.speed,
            volume = player.volume
        )
        runCatching {
            playbackQueueStateStore.write(state)
        }.onFailure { error ->
            android.util.Log.w("PlaylistPlayer", "Не удалось сохранить состояние очереди", error)
        }
    }

    private suspend fun restorePlaybackState(player: MediaController) {
        val state = playbackQueueStateStore.read() ?: return
        val restoredTracks = state.trackIds.mapNotNull { dao.getTrack(it) }
        if (restoredTracks.isEmpty()) {
            playbackQueueStateStore.clear()
            return
        }

        val currentId = state.trackIds.getOrNull(state.currentIndex)
        val restoredIndex = restoredTracks.indexOfFirst { it.id == currentId }.takeIf { it >= 0 } ?: 0
        queueTracks = restoredTracks
        queueOriginalTracks = state.originalTrackIds.mapNotNull { id -> dao.getTrack(id) }
            .ifEmpty { restoredTracks }
        queueIndex = restoredIndex
        shuffleEnabled = state.shuffleEnabled
        appRepeatMode = state.repeatMode
        repeatEnabled = appRepeatMode != Player.REPEAT_MODE_OFF
        volume = state.volume
        playbackSpeed = state.playbackSpeed
        player.volume = volume
        player.setPlaybackParameters(PlaybackParameters(playbackSpeed, 1f))

        val activeTrack = restoredTracks[restoredIndex]
        if (player.currentMediaItem?.mediaId == activeTrack.id) {
            // The service survived an Activity recreation: keep its live decoder and position.
            positionMs = player.currentPosition.coerceAtLeast(0L)
            return
        }

        // The process/session was recreated. Restore the logical queue and seek position,
        // but leave playback paused so opening the app never unexpectedly starts audio.
        val item = runCatching { mediaItemFor(activeTrack) }.getOrNull()
        if (item != null) {
            player.setMediaItem(item)
            player.prepare()
            player.seekTo(state.positionMs)
            player.pause()
            positionMs = state.positionMs
            nowPlaying = activeTrack.title
            nowPlayingArtist = activeTrack.artist
            nowPlayingArtworkUri = activeTrack.coverPath?.let { Uri.fromFile(File(it)).toString() }
                ?: activeTrack.coverUrl
        } else {
            importMessage = "Очередь восстановлена, но аудио текущего трека пока недоступно."
        }
    }

    private suspend fun mediaItemFor(track: TrackEntity): MediaItem? {
        val uri = when {
            !track.localUri.isNullOrBlank() -> track.localUri
            !track.vkAudioId.isNullOrBlank() -> vkClient.resolveAudioUrl(track)
            track.source == TrackSource.YANDEX -> yandexMusicClient.resolveAudioUrl(track)
            track.source == TrackSource.VK -> VkClient().resolveAudioUrl(track)
            else -> null
        } ?: return null
        val artwork = track.coverPath?.let { Uri.fromFile(File(it)) }
            ?: track.coverUrl?.let(Uri::parse)
        return MediaItem.Builder()
            .setMediaId(track.id)
            .setUri(Uri.parse(uri))
            .setMediaMetadata(
                MediaMetadata.Builder()
                    .setTitle(track.title)
                    .setArtist(track.artist)
                    .setArtworkUri(artwork)
                    .build()
            )
            .build()
    }

    private fun refreshQueuedTrack(updated: TrackEntity) {
        val index = queueTracks.indexOfFirst { it.id == updated.id }
        if (index < 0) return
        queueTracks = queueTracks.toMutableList().also { it[index] = updated }
        val active = controller ?: return
        if (active.currentMediaItemIndex != index) return
        lifecycleScope.launch {
            runCatching { mediaItemFor(updated) }
                .onSuccess { item -> if (item != null) active.replaceMediaItem(index, item) }
                .onFailure { error -> importMessage = error.message ?: "Не удалось обновить источник текущего трека." }
        }
    }

    private fun playQueue(tracks: List<TrackEntity>, startIndex: Int, shuffle: Boolean? = null) {
        if (tracks.isEmpty() || startIndex !in tracks.indices) return
        shuffle?.let { shuffleEnabled = it }
        queueOriginalTracks = tracks
        if (shuffleEnabled) {
            val selected = tracks[startIndex]
            queueTracks = listOf(selected) + tracks.filterIndexed { index, _ -> index != startIndex }.shuffled()
            queueIndex = 0
        } else {
            queueTracks = tracks
            queueIndex = startIndex
        }
        startQueueTrack(queueTracks, queueIndex)
    }

    private fun startQueueTrack(tracks: List<TrackEntity>, startIndex: Int) {
        if (tracks.isEmpty() || startIndex !in tracks.indices) return
        queueTracks = tracks
        queueIndex = startIndex
        controller?.let(::persistPlaybackState)
        queueResolving = true
        importMessage = null
        val generation = ++queueLoadGeneration
        resolveAndStartQueueTrack(tracks, startIndex, generation, 0)
    }

    // iOS PlayerManager keeps the complete logical queue immediately and resolves
    // only the selected track. This avoids waiting for every VK/Yandex URL before
    // Next/Previous or queue selection can work.
    private fun resolveAndStartQueueTrack(
        tracks: List<TrackEntity>,
        index: Int,
        generation: Long,
        failureCount: Int
    ) {
        val selected = tracks.getOrNull(index) ?: return
        lifecycleScope.launch {
            val active = controller
            if (active == null) {
                if (generation == queueLoadGeneration) {
                    queueResolving = false
                    importMessage = "Плеер ещё подключается, попробуй снова через секунду"
                }
                return@launch
            }

            val selectedItem = runCatching { mediaItemFor(selected) }
                .onFailure { error ->
                    android.util.Log.e("PlaylistPlayer", "Не удалось запустить трек: ${selected.title}", error)
                }
                .getOrNull()
            if (generation != queueLoadGeneration || controller !== active) return@launch

            if (selectedItem == null) {
                if (failureCount < 5) {
                    val nextIndex = index + 1
                    if (nextIndex < tracks.size) {
                        queueIndex = nextIndex
                        resolveAndStartQueueTrack(tracks, nextIndex, generation, failureCount + 1)
                    } else {
                        queueResolving = false
                        importMessage = "Не удалось получить аудио для «${selected.title}»."
                    }
                } else {
                    queueResolving = false
                    importMessage = "Не удалось найти доступный аудиопоток в очереди."
                }
                return@launch
            }

            active.setMediaItem(selectedItem)
            active.prepare()
            active.play()
            queueResolving = false
            queueIndex = index
        }
    }

    private fun skipToNext() {
        val tracks = queueTracks
        if (tracks.isEmpty()) return
        val nextIndex = if (queueIndex + 1 < tracks.size) queueIndex + 1 else 0
        playQueue(tracks, nextIndex)
    }

    private fun skipToPrevious() {
        val tracks = queueTracks
        if (tracks.isEmpty()) return
        val active = controller
        if (!queueResolving && active != null && active.currentPosition > 3_000L) {
            active.seekTo(0L)
            active.play()
            return
        }
        val previousIndex = when {
            queueIndex > 0 -> queueIndex - 1
            appRepeatMode == Player.REPEAT_MODE_ALL -> tracks.lastIndex
            else -> queueIndex
        }
        startQueueTrack(tracks, previousIndex)
    }

    private fun advanceQueueAutomatically() {
        val tracks = queueTracks
        if (tracks.isEmpty()) return
        if (queueIndex + 1 < tracks.size) {
            startQueueTrack(tracks, queueIndex + 1)
        } else if (appRepeatMode == Player.REPEAT_MODE_ALL) {
            startQueueTrack(tracks, 0)
        } else {
            controller?.pause()
            controller?.seekTo(0L)
        }
    }

    private fun updateKeepScreenAwake() {
        if (keepScreenAwake && isPlaying) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    private fun togglePlayback() {
        if (hapticsEnabled) window.decorView.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        controller?.let { if (it.isPlaying) it.pause() else it.play() }
    }

    override fun onDestroy() {
        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        spectrumCapture?.stop()
        spectrumCapture = null
        audioEffects.release()
        controller?.let(::persistPlaybackState)
        controller?.release()
        controller = null
        controllerFuture?.cancel(true)
        controllerFuture = null
        super.onDestroy()
    }

    private fun loadEqualizerSettings() {
        val prefs = getSharedPreferences("audio-effects", MODE_PRIVATE)
        eqEnabled = prefs.getBoolean("enabled", true)
        eqGains = prefs.getString("gains", "0,0,0,0,0").orEmpty().split(",")
            .mapNotNull { it.toFloatOrNull() }.take(5).let { values ->
                if (values.size == 5) values.map { it.coerceIn(-12f, 12f) } else listOf(0f, 0f, 0f, 0f, 0f)
            }
        eqPresetName = prefs.getString("preset", "Плоский")
        val frequencies = prefs.getString("frequencies", "60,230,910,3600,14000").orEmpty()
            .split(",").mapNotNull { it.toFloatOrNull() }.take(5)
            .let { if (it.size == 5) it else listOf(60f, 230f, 910f, 3600f, 14000f) }
        val qValues = prefs.getString("q_values", "1,1,1,1,1").orEmpty()
            .split(",").mapNotNull { it.toFloatOrNull() }.take(5)
            .let { if (it.size == 5) it else List(5) { 1f } }
        ParametricEqSettings.update(ParametricEqParameters(eqEnabled, eqGains, frequencies, qValues))
        val raw = prefs.getString("user_presets", "").orEmpty()
        eqUserPresets = runCatching {
            val json = org.json.JSONObject(raw)
            fun readValues(array: org.json.JSONArray, fallback: List<Float>, min: Float, max: Float): List<Float> =
                (0 until minOf(array.length(), 5)).map { array.getDouble(it).toFloat().coerceIn(min, max) }
                    .let { if (it.size == 5) it else fallback }
            json.keys().asSequence().mapNotNull { key ->
                val entry = json.get(key)
                val preset = when (entry) {
                    is org.json.JSONArray -> UserEqPreset(
                        readValues(entry, List(5) { 0f }, -12f, 12f),
                        listOf(60f, 230f, 910f, 3600f, 14000f),
                        List(5) { 1f }
                    )
                    is org.json.JSONObject -> {
                        val defaults = listOf(60f, 230f, 910f, 3600f, 14000f)
                        UserEqPreset(
                            readValues(entry.optJSONArray("gains") ?: org.json.JSONArray(), List(5) { 0f }, -12f, 12f),
                            readValues(entry.optJSONArray("frequencies") ?: org.json.JSONArray(), defaults, 20f, 20000f),
                            readValues(entry.optJSONArray("qValues") ?: org.json.JSONArray(), List(5) { 1f }, 0.3f, 10f)
                        )
                    }
                    else -> null
                }
                if (preset != null) key to preset else null
            }.toMap()
        }.getOrDefault(emptyMap())
    }

    private fun persistEqualizerSettings() {
        getSharedPreferences("audio-effects", MODE_PRIVATE).edit()
            .putBoolean("enabled", eqEnabled)
            .putString("gains", eqGains.joinToString(","))
            .putString("preset", eqPresetName)
            .apply()
    }

    private fun persistUserPresets() {
        val json = org.json.JSONObject()
        eqUserPresets.forEach { (name, preset) ->
            json.put(name, org.json.JSONObject()
                .put("gains", org.json.JSONArray(preset.gains))
                .put("frequencies", org.json.JSONArray(preset.frequencies))
                .put("qValues", org.json.JSONArray(preset.qValues)))
        }
        getSharedPreferences("audio-effects", MODE_PRIVATE).edit().putString("user_presets", json.toString()).apply()
    }

    private fun updateSpectrumSurface(surface: String, enabled: Boolean) {
        when (surface) {
            "library" -> spectrumLibraryEnabled = enabled
            "mini" -> spectrumMiniPlayerEnabled = enabled
            "full" -> spectrumFullPlayerEnabled = enabled
        }
        getSharedPreferences("app-preferences", MODE_PRIVATE).edit()
            .putBoolean("spectrum_library_enabled", spectrumLibraryEnabled)
            .putBoolean("spectrum_mini_enabled", spectrumMiniPlayerEnabled)
            .putBoolean("spectrum_full_enabled", spectrumFullPlayerEnabled)
            .apply()
        requestSpectrumCapture(spectrumLibraryEnabled || spectrumMiniPlayerEnabled || spectrumFullPlayerEnabled)
    }

    private fun requestSpectrumCapture(enabled: Boolean) {
        if (!enabled) {
            spectrumEnabled = false
            spectrumCapture?.stop()
            spectrumCapture = null
            spectrumHistory = emptyList()
            return
        }
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            spectrumEnabled = true
            spectrumPermission.launch(Manifest.permission.RECORD_AUDIO)
            return
        }
        spectrumEnabled = true
        enableSpectrumCapture()
    }

    private fun enableSpectrumCapture() {
        if (!spectrumEnabled) return
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return
        val sessionId = PlaybackService.currentAudioSessionId
        if (sessionId <= 0) {
            importMessage = "FFT-спектр появится после начала воспроизведения."
            return
        }
        spectrumCapture?.stop()
        spectrumCapture = AudioSpectrumCapture(
            onFrame = { frame ->
                runOnUiThread {
                    spectrumHistory = (spectrumHistory + listOf(frame)).takeLast(72)
                }
            },
            onError = { error ->
                runOnUiThread {
                    importMessage = "Не удалось запустить анализатор: ${error.message ?: "Visualizer недоступен"}"
                }
            }
        ).also { it.start(sessionId) }
    }

    private fun importSummary(playlists: Int, tracks: Int, failures: List<String>): String =
        buildString {
            append("Добавлено треков: $tracks")
            if (playlists > 0) append(" · плейлистов: $playlists")
            if (failures.isNotEmpty()) append("\nОшибки: ").append(failures.joinToString("\n"))
            if (tracks == 0 && failures.isEmpty()) append("\nАудиофайлы не найдены.")
        }
}

@Composable
private fun IosAppBackground() {
    val ambient = rememberInfiniteTransition(label = "ambient-background")
    val phase by ambient.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 22_000, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse
        ),
        label = "ambient-phase"
    )
    Canvas(Modifier.fillMaxSize()) {
        val light = appearanceThemeName == "light"
        val firstCenter = Offset(size.width * (0.13f + phase * 0.10f), size.height * (0.10f + phase * 0.06f))
        val secondCenter = Offset(size.width * (0.90f - phase * 0.11f), size.height * (0.86f - phase * 0.08f))
        val glowRadius = size.width * 0.9f
        val warmGlow = when (appearanceThemeName) {
            "light" -> Color(0xFFE7B6BD)
            "graphite" -> Color(0xFF916A7B)
            else -> AccentColor
        }
        val softGlow = when (appearanceThemeName) {
            "light" -> Color(0xFFB9B0D1)
            "graphite" -> Color(0xFF75667F)
            else -> Violet
        }
        drawRect(
            Brush.linearGradient(
                listOf(Night, BackgroundBottom, if (light) Color(0xFFF3E8E4) else Color(0xFF242229)),
                start = Offset.Zero,
                end = Offset(size.width, size.height)
            )
        )
        drawCircle(
            brush = Brush.radialGradient(
                listOf(warmGlow.copy(alpha = if (light) 0.34f else 0.26f), Color.Transparent),
                center = firstCenter,
                radius = glowRadius
            ),
            radius = glowRadius,
            center = firstCenter
        )
        drawCircle(
            brush = Brush.radialGradient(
                listOf(softGlow.copy(alpha = if (light) 0.30f else 0.19f), Color.Transparent),
                center = secondCenter,
                radius = glowRadius * 0.82f
            ),
            radius = glowRadius * 0.82f,
            center = secondCenter
        )
    }
}

private fun Modifier.settingsGlassPanel(shape: RoundedCornerShape): Modifier = this
    .clip(shape)
    .background(
        Brush.linearGradient(
            listOf(
                Panel.copy(alpha = 0.96f),
                PanelVariant.copy(alpha = 0.91f),
                BackgroundBottom.copy(alpha = 0.94f)
            )
        )
    )
    .border(
        1.dp,
        Brush.linearGradient(
            listOf(
                AccentColor.copy(alpha = 0.25f),
                Color.White.copy(alpha = 0.075f),
                Violet.copy(alpha = 0.15f)
            )
        ),
        shape
    )

@Composable
private fun IosSearchField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier
) {
    Row(
        modifier = modifier
            .height(48.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(
                Brush.linearGradient(
                    listOf(Color(0x2BFFFFFF), Color(0x12FFFFFF), AccentColor.copy(alpha = 0.075f))
                )
            )
            .border(
                1.dp,
                Brush.linearGradient(listOf(AccentColor.copy(alpha = 0.48f), Color.White.copy(alpha = 0.12f))),
                RoundedCornerShape(12.dp)
            )
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Icon(Icons.Default.Search, contentDescription = null, tint = AccentColor, modifier = Modifier.size(19.dp))
        Spacer(Modifier.width(10.dp))
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (value.isEmpty()) {
                Text(placeholder, color = Color(0xFFAAA7BC), style = MaterialTheme.typography.bodyMedium)
            }
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                singleLine = true,
                textStyle = MaterialTheme.typography.bodyMedium.copy(color = MaterialTheme.colorScheme.onBackground),
                cursorBrush = Brush.verticalGradient(listOf(AccentColor, Violet)),
                modifier = Modifier.fillMaxWidth()
            )
        }
        if (value.isNotEmpty()) {
            IconButton(onClick = { onValueChange("") }, modifier = Modifier.size(30.dp)) {
                Icon(Icons.Default.Close, contentDescription = "Очистить поиск", tint = Color.LightGray, modifier = Modifier.size(16.dp))
            }
        }
    }
}

@Composable
private fun PlaylistPlayerApp(
    playlists: Flow<List<PlaylistEntity>>,
    tracks: Flow<List<TrackEntity>>,
    favoriteTracks: Flow<List<TrackEntity>>,
    selectedPlaylistId: String?,
    importMessage: String?,
    offlineStorageBytes: Long,
    spectrumLibraryEnabled: Boolean,
    spectrumMiniPlayerEnabled: Boolean,
    spectrumFullPlayerEnabled: Boolean,
    spectrumHistory: List<List<Float>>,
    hapticsEnabled: Boolean,
    keepScreenAwake: Boolean,
    showRecentTracks: Boolean,
    showWeeklyStats: Boolean,
    coverAnimationEnabled: Boolean,
    accentColorName: String,
    appearanceThemeName: String,
    onAppearanceThemeChange: (String) -> Unit,
    onAccentColorChange: (String) -> Unit,
    onCoverAnimationChange: (Boolean) -> Unit,
    onHapticsChange: (Boolean) -> Unit,
    onKeepScreenAwakeChange: (Boolean) -> Unit,
    onShowRecentTracksChange: (Boolean) -> Unit,
    onShowWeeklyStatsChange: (Boolean) -> Unit,
    offlineBatchRunning: Boolean,
    offlineBatchPlaylistId: String?,
    offlineBatchProcessed: Int,
    offlineBatchTotal: Int,
    offlineBatchCurrent: String,
    offlineBatchMessage: String?,
    nowPlaying: String,
    nowPlayingArtist: String,
    nowPlayingArtworkUri: String?,
    isPlaying: Boolean,
    shuffleEnabled: Boolean,
    repeatEnabled: Boolean,
    positionMs: Long,
    durationMs: Long,
    volume: Float,
    playbackSpeed: Float,
    queueTracks: List<TrackEntity>,
    queueIndex: Int,
    recentPlayedTracks: List<TrackEntity>,
    weeklyListeningSeconds: Long,
    weeklyTrackStarts: Int,
    yandexConnected: Boolean,
    spotifyClientId: String,
    spotifyConnected: Boolean,
    spotifyAuthMessage: String?,
    spotifyLoginPending: Boolean,
    onSpotifyClientIdChange: (String) -> Unit,
    onSpotifySignIn: () -> Unit,
    onSpotifyDisconnect: () -> Unit,
    onImportSpotifyAccount: () -> Unit,
    yandexLoginCode: String?,
    yandexAuthMessage: String?,
    yandexLoginPending: Boolean,
    appleMusicDeveloperToken: String,
    onAppleMusicDeveloperTokenChange: (String) -> Unit,
    onYandexSignIn: () -> Unit,
    onYandexDisconnect: () -> Unit,
    onImportYandexAccount: () -> Unit,
    onOpenPlaylist: (String) -> Unit,
    onSharePlaylist: (String, List<TrackEntity>) -> Unit,
    onCreatePlaylist: (String) -> Unit,
    onRenamePlaylist: (String, String) -> Unit,
    onPinPlaylist: (String, Boolean) -> Unit,
    onMovePlaylist: (String, Int) -> Unit,
    onDeletePlaylist: (String) -> Unit,
    onDownloadPlaylist: (String) -> Unit,
    onCancelOfflineDownload: () -> Unit,
    onClearOfflineDownloads: () -> Unit,
    sleepRemainingSeconds: Long,
    sleepAfterTrack: Boolean,
    onSetSleepTimer: (Int?) -> Unit,
    onSleepAfterTrack: () -> Unit,
    eqEnabled: Boolean,
    eqGains: List<Float>,
    eqPresetName: String?,
    eqUserPresets: Map<String, UserEqPreset>,
    onEqEnabledChange: (Boolean) -> Unit,
    onEqGainChange: (Int, Float) -> Unit,
    onApplyEqPreset: (String) -> Unit,
    onSaveEqPreset: (String) -> Unit,
    onDeleteEqPreset: (String) -> Unit,
    onResetEq: () -> Unit,
    onEqualizerVisibilityChange: (Boolean) -> Unit,
    onSpectrumLibraryToggle: (Boolean) -> Unit,
    onSpectrumMiniPlayerToggle: (Boolean) -> Unit,
    onSpectrumFullPlayerToggle: (Boolean) -> Unit,
    onDeleteTrack: (String) -> Unit,
    onDownloadTrack: (TrackEntity) -> Unit,
    onRemoveOffline: (TrackEntity) -> Unit,
    onToggleFavorite: (TrackEntity) -> Unit,
    onEditTrack: (TrackEntity, String, String) -> Unit,
    onLinkVkAudio: (TrackEntity, String) -> Unit,
    onPickTrackAudio: (TrackEntity) -> Unit,
    onUnlinkLocalAudio: (TrackEntity) -> Unit,
    onTransferTracks: (List<TrackEntity>, String, Boolean) -> Unit,
    onReorderTrack: (TrackEntity, Int) -> Unit,
    onPlayNext: (TrackEntity) -> Unit,
    onMoveQueueItem: (Int, Int) -> Unit,
    onBackToLibrary: () -> Unit,
    onPickAudio: () -> Unit,
    onPickFolder: () -> Unit,
    onImportLink: (String) -> Unit,
    onRefreshPlaylist: (String) -> Unit,
    onToggleRemoveMissing: (String, Boolean) -> Unit,
    onPlayTrack: (List<TrackEntity>, Int) -> Unit,
    onPlayAllTracks: (List<TrackEntity>, Boolean) -> Unit,
    onClearPlaylistOffline: (String) -> Unit,
    onTogglePlayback: () -> Unit,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
    onToggleShuffle: () -> Unit,
    onToggleRepeat: () -> Unit,
    onSeek: (Long) -> Unit,
    onVolumeChange: (Float) -> Unit,
    onSpeedChange: () -> Unit,
    onSelectQueueItem: (Int) -> Unit,
    onRemoveQueueItem: (Int) -> Unit,
    onClearUpcomingQueue: () -> Unit
) {
    var showFullPlayer by remember { mutableStateOf(false) }
    val miniPlayerHazeState = remember { HazeState() }
    var showEqualizer by remember { mutableStateOf(false) }
    var selected by remember { mutableIntStateOf(0) }
    val storedLibrary by playlists.collectAsState(initial = emptyList())

    val library = remember(storedLibrary) { storedLibrary.filter { it.id != LibraryIds.FAVORITES } }
    val trackList by tracks.collectAsState(initial = emptyList())
    val favoriteList by favoriteTracks.collectAsState(initial = emptyList())
    val favoriteKeys = remember(favoriteList) { favoriteList.map { it.favoriteKey }.toSet() }
    var showAddMenu by remember { mutableStateOf(false) }
    var showPlayAllMenu by remember { mutableStateOf(false) }
    var showGlobalImportDialog by remember { mutableStateOf(false) }
    var globalImportLink by remember { mutableStateOf("") }
    var editingPlaylists by remember { mutableStateOf(false) }
    MaterialTheme(
        colorScheme = if (appearanceThemeName == "light") lightColorScheme(
            primary = AccentColor,
            secondary = Violet,
            background = Night,
            surface = Panel,
            onPrimary = Color.White,
            onSecondary = Color(0xFF302B32),
            onBackground = Color(0xFF302B32),
            onSurface = Color(0xFF302B32),
            surfaceVariant = PanelVariant,
            onSurfaceVariant = Color(0xFF655D68),
            surfaceTint = AccentColor,
            surfaceDim = SurfaceDim,
            surfaceBright = SurfaceBright,
            surfaceContainerLowest = Color(0xFFFFFCF8),
            surfaceContainerLow = Panel,
            surfaceContainer = Panel,
            surfaceContainerHigh = PanelVariant,
            surfaceContainerHighest = PanelVariant,
            outline = Color(0xFF8A7B8A).copy(alpha = 0.30f),
            outlineVariant = Color(0xFF8A7B8A).copy(alpha = 0.18f),
            error = Color(0xFFB63D58)
        ) else darkColorScheme(
            primary = AccentColor,
            secondary = Violet,
            background = Night,
            surface = Panel,
            onPrimary = Color.White,
            onSecondary = Color.White,
            onBackground = Color(0xFFF4F0F2),
            onSurface = Color(0xFFF4F0F2),
            surfaceVariant = PanelVariant,
            onSurfaceVariant = Color(0xFFB9B2BD),
            surfaceTint = AccentColor,
            surfaceDim = SurfaceDim,
            surfaceBright = SurfaceBright,
            surfaceContainerLowest = Night,
            surfaceContainerLow = Panel,
            surfaceContainer = Panel,
            surfaceContainerHigh = Panel,
            surfaceContainerHighest = PanelVariant,
            outline = Color.White.copy(alpha = 0.22f),
            outlineVariant = Color.White.copy(alpha = 0.11f),
            error = Color(0xFFFF7B8D)
        )
    ) {
        CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides 36.dp) {
        Box(Modifier.fillMaxSize()) {
            IosAppBackground()
            Scaffold(
                modifier = Modifier.fillMaxSize(),
                containerColor = Color.Transparent
            ) { padding ->
                Box(Modifier.fillMaxSize().padding(padding)) {
                    Column(
                        Modifier.fillMaxSize().padding(horizontal = 12.dp).haze(state = miniPlayerHazeState)
                    ) {
                    Row(
                        Modifier.fillMaxWidth().padding(top = 2.dp, bottom = 4.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        if (selected != 0 || selectedPlaylistId != null) {
                            IconButton(onClick = { if (selected != 0) selected = 0 else onBackToLibrary() }, modifier = Modifier.size(36.dp)) {
                                Icon(Icons.Default.ArrowBack, contentDescription = "Назад", tint = MaterialTheme.colorScheme.onBackground)
                            }
                        } else {
                            IconButton(
                                onClick = { selected = 1 },
                                modifier = Modifier.padding(vertical = 5.dp).size(36.dp).clip(RoundedCornerShape(12.dp))
                                    .background(Color.White.copy(alpha = 0.075f))
                                    .border(1.dp, AccentColor.copy(alpha = 0.28f), RoundedCornerShape(12.dp))
                            ) { Icon(Icons.Default.Settings, contentDescription = "Настройки", tint = AccentColor, modifier = Modifier.size(19.dp)) }
                            IconButton(onClick = { showEqualizer = true; onEqualizerVisibilityChange(true) }, modifier = Modifier.padding(vertical = 5.dp).size(36.dp)) {
                                Icon(Icons.Default.Tune, contentDescription = "Эквалайзер", tint = MaterialTheme.colorScheme.onBackground, modifier = Modifier.size(21.dp))
                            }
                        }
                        Text(
                            when {
                                selected == 1 -> "Настройки"
                                selectedPlaylistId != null -> library.firstOrNull { it.id == selectedPlaylistId }?.title ?: "Плейлист"
                                else -> "Музыка"
                            },
                            color = MaterialTheme.colorScheme.onBackground,
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            modifier = Modifier.weight(1f).padding(start = 8.dp)
                        )
                        if (selected == 0 && selectedPlaylistId == null) {
                            IconButton(
                                onClick = {
                                    editingPlaylists = !editingPlaylists
                                },
                                modifier = Modifier.padding(start = 5.dp, end = 5.dp, top = 5.dp, bottom = 5.dp).size(36.dp)
                                    .clip(CircleShape)
                                    .background(if (editingPlaylists) AccentColor.copy(alpha = 0.18f) else Color.White.copy(alpha = 0.045f))
                            ) {
                                Icon(Icons.Default.Edit, contentDescription = if (editingPlaylists) "Готово" else "Редактировать плейлисты",
                                    tint = if (editingPlaylists) AccentColor else Color.White, modifier = Modifier.size(19.dp))
                            }
                            val allPlaylistTracks = remember(library, trackList) {
                                val playableByPlaylist = trackList.asSequence()
                                    .filter { it.isPlayable }
                                    .groupBy { it.playlistId }
                                library.sortedBy { it.sortOrder }.flatMap { playlist ->
                                    playableByPlaylist[playlist.id].orEmpty().sortedBy { it.sortOrder }
                                }
                            }
                            Box {
                                IconButton(
                                    onClick = { showPlayAllMenu = true },
                                    enabled = allPlaylistTracks.isNotEmpty(),
                                    modifier = Modifier.padding(horizontal = 5.dp, vertical = 5.dp).size(36.dp)
                                        .clip(CircleShape).background(Color.White.copy(alpha = 0.07f))
                                ) {
                                    Icon(Icons.Default.PlayArrow, contentDescription = "Воспроизведение всех плейлистов",
                                        tint = if (allPlaylistTracks.isNotEmpty()) Color.White else Color.Gray, modifier = Modifier.size(23.dp))
                                }
                                DropdownMenu(expanded = showPlayAllMenu, onDismissRequest = { showPlayAllMenu = false }) {
                                    DropdownMenuItem(
                                        text = { Text("Все плейлисты по порядку") },
                                        onClick = {
                                            onPlayAllTracks(allPlaylistTracks, false)
                                            showPlayAllMenu = false
                                        }
                                    )
                                    DropdownMenuItem(
                                        text = { Text("Все плейлисты вперемешку") },
                                        onClick = {
                                            onPlayAllTracks(allPlaylistTracks, true)
                                            showPlayAllMenu = false
                                        }
                                    )
                                }
                            }
                            Box {
                                IconButton(
                                    onClick = { showAddMenu = true },
                                    modifier = Modifier.padding(start = 5.dp, top = 5.dp, bottom = 5.dp).size(36.dp).clip(CircleShape)
                                        .background(Brush.linearGradient(listOf(AccentColor, AccentColor.copy(alpha = 0.72f), Violet)))
                                ) { Icon(Icons.Default.Add, contentDescription = "Добавить", tint = Color.White, modifier = Modifier.size(22.dp)) }
                                DropdownMenu(expanded = showAddMenu, onDismissRequest = { showAddMenu = false }) {
                                    DropdownMenuItem(text = { Text("Создать плейлист") }, onClick = { onCreatePlaylist("Новый плейлист"); showAddMenu = false })
                                    DropdownMenuItem(text = { Text("Добавить аудиофайлы") }, onClick = { onPickAudio(); showAddMenu = false })
                                    DropdownMenuItem(text = { Text("Импортировать плейлист или трек") }, onClick = { showGlobalImportDialog = true; showAddMenu = false })
                                    DropdownMenuItem(text = { Text("Импортировать папку") }, onClick = { onPickFolder(); showAddMenu = false })
                                }
                            }
                        }
                    }
                    if (selected == 0) {
                        if (selectedPlaylistId == null) {
                            LibraryScreen(library, trackList, importMessage, onPickAudio, onPickFolder, onImportLink, onOpenPlaylist, onCreatePlaylist, onRenamePlaylist, onPinPlaylist, onMovePlaylist, onDeletePlaylist, editingPlaylists, onPlayTrack, hapticsEnabled, nowPlaying != "Ничего не воспроизводится", recentPlayedTracks, weeklyListeningSeconds, weeklyTrackStarts, showRecentTracks, showWeeklyStats)
                        } else {
                            PlaylistDetailScreen(library.firstOrNull { it.id == selectedPlaylistId }?.title ?: "Плейлист", selectedPlaylistId, library, trackList, favoriteKeys, importMessage, onSharePlaylist, onPlayTrack, onDeleteTrack, onDownloadTrack, onRemoveOffline, onDownloadPlaylist, onClearPlaylistOffline, offlineBatchRunning, offlineBatchPlaylistId, offlineBatchProcessed, offlineBatchTotal, offlineBatchCurrent, offlineBatchMessage, onCancelOfflineDownload, onToggleFavorite, onEditTrack, onLinkVkAudio, onPickTrackAudio, onUnlinkLocalAudio, onTransferTracks, onReorderTrack, onPlayNext, onRefreshPlaylist, library.firstOrNull { it.id == selectedPlaylistId }?.sourceUrl, library.firstOrNull { it.id == selectedPlaylistId }?.removeMissingOnSync ?: false, onToggleRemoveMissing, queueTracks.getOrNull(queueIndex)?.id, isPlaying, spectrumLibraryEnabled, spectrumHistory, hapticsEnabled, nowPlaying != "Ничего не воспроизводится")
                        }
                    } else {
                        SettingsScreen(
                            modifier = Modifier.weight(1f),
                            yandexConnected = yandexConnected,
                            spotifyClientId = spotifyClientId, spotifyConnected = spotifyConnected,
                            spotifyAuthMessage = spotifyAuthMessage, spotifyLoginPending = spotifyLoginPending,
                            onSpotifyClientIdChange = onSpotifyClientIdChange,
                            onSpotifySignIn = onSpotifySignIn, onSpotifyDisconnect = onSpotifyDisconnect,
                            onImportSpotifyAccount = onImportSpotifyAccount,
                            yandexLoginCode = yandexLoginCode, yandexAuthMessage = yandexAuthMessage,
                            yandexLoginPending = yandexLoginPending, onYandexSignIn = onYandexSignIn, onYandexDisconnect = onYandexDisconnect,
                            onImportYandexAccount = onImportYandexAccount,
                             appleMusicDeveloperToken = appleMusicDeveloperToken,
                            onAppleMusicDeveloperTokenChange = onAppleMusicDeveloperTokenChange, offlineStorageBytes = offlineStorageBytes,
                            onClearOfflineDownloads = onClearOfflineDownloads, sleepRemainingSeconds = sleepRemainingSeconds,
                            sleepAfterTrack = sleepAfterTrack, onSetSleepTimer = onSetSleepTimer, onSleepAfterTrack = onSleepAfterTrack,
                            eqEnabled = eqEnabled, eqGains = eqGains, eqPresetName = eqPresetName, eqUserPresets = eqUserPresets,
                            spectrumLibraryEnabled = spectrumLibraryEnabled, spectrumMiniPlayerEnabled = spectrumMiniPlayerEnabled,
                             spectrumFullPlayerEnabled = spectrumFullPlayerEnabled, hapticsEnabled = hapticsEnabled, keepScreenAwake = keepScreenAwake,
                            coverAnimationEnabled = coverAnimationEnabled, accentColorName = accentColorName,
                            appearanceThemeName = appearanceThemeName, onAppearanceThemeChange = onAppearanceThemeChange,
                            onAccentColorChange = onAccentColorChange,
                            showRecentTracks = showRecentTracks, showWeeklyStats = showWeeklyStats,
                            miniPlayerVisible = nowPlaying != "Ничего не воспроизводится",
                            onShowRecentTracksChange = onShowRecentTracksChange, onShowWeeklyStatsChange = onShowWeeklyStatsChange,
                            onCoverAnimationChange = onCoverAnimationChange, onHapticsChange = onHapticsChange,
                            onKeepScreenAwakeChange = onKeepScreenAwakeChange, onEqEnabledChange = onEqEnabledChange,
                            onEqGainChange = onEqGainChange, onApplyEqPreset = onApplyEqPreset, onSaveEqPreset = onSaveEqPreset,
                            onDeleteEqPreset = onDeleteEqPreset,
                            onResetEq = onResetEq,
                            onEqualizerVisibilityChange = onEqualizerVisibilityChange,
                            spectrumHistory = spectrumHistory,
                             onSpectrumLibraryToggle = onSpectrumLibraryToggle,
                             onSpectrumMiniPlayerToggle = onSpectrumMiniPlayerToggle,
                             onSpectrumFullPlayerToggle = onSpectrumFullPlayerToggle
                        )
                    }
                    }
                    if (nowPlaying != "Ничего не воспроизводится") {
                        MiniPlayer(nowPlaying, nowPlayingArtist, nowPlayingArtworkUri, isPlaying, coverAnimationEnabled,
                            positionMs, durationMs, onTogglePlayback, onPrevious, onNext, hapticsEnabled, spectrumMiniPlayerEnabled, spectrumHistory,
                            hazeState = miniPlayerHazeState,
                            modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                                .padding(horizontal = 14.dp).padding(bottom = 8.dp),
                            onExpand = { showFullPlayer = true })
                    }
                }
            }
        }
        if (showEqualizer) {
            EqualizerDialog(
                enabled = eqEnabled, gains = eqGains, selectedPreset = eqPresetName, userPresets = eqUserPresets,
                onEnabledChange = onEqEnabledChange, onGainChange = onEqGainChange, onApplyPreset = onApplyEqPreset,
                onSavePreset = onSaveEqPreset, onDeletePreset = onDeleteEqPreset,
                onReset = onResetEq, spectrumHistory = spectrumHistory,
                onDismiss = { showEqualizer = false; onEqualizerVisibilityChange(false) }
            )
        }
        if (showGlobalImportDialog) {
            AlertDialog(
                onDismissRequest = { showGlobalImportDialog = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
                title = { Text("Импорт плейлиста или трека") },
                text = {
                    OutlinedTextField(
                        value = globalImportLink,
                        onValueChange = { globalImportLink = it },
                        label = { Text("Ссылка на плейлист или отдельный трек") },
                        placeholder = { Text("VK, Яндекс Музыка или Apple Music") },
                        singleLine = true
                    )
                },
                confirmButton = {
                    TextButton(
                        onClick = {
                            onImportLink(globalImportLink.trim())
                            globalImportLink = ""
                            showGlobalImportDialog = false
                        },
                        enabled = globalImportLink.isNotBlank()
                    ) { Text("Импортировать") }
                },
                dismissButton = { TextButton(onClick = { showGlobalImportDialog = false }) { Text("Отмена") } }
            )
        }
        if (showFullPlayer) {
            FullPlayerDialog(
                playlists = library,
                currentTrack = queueTracks.getOrNull(queueIndex),
                favoriteKeys = favoriteKeys,
                onDeleteTrack = onDeleteTrack,
                onRemoveOffline = onRemoveOffline,
                onTransferTracks = onTransferTracks,
                onToggleFavorite = onToggleFavorite,
                onEditTrack = onEditTrack,
                onLinkVkAudio = onLinkVkAudio,
                onPickTrackAudio = onPickTrackAudio,
                onUnlinkLocalAudio = onUnlinkLocalAudio,
                onPlayNext = onPlayNext,
                title = nowPlaying,
                artist = nowPlayingArtist,
                artworkUri = nowPlayingArtworkUri,
                sleepRemainingSeconds = sleepRemainingSeconds,
                sleepAfterTrack = sleepAfterTrack,
                onSetSleepTimer = onSetSleepTimer,
                onSleepAfterTrack = onSleepAfterTrack,
                playing = isPlaying,
                coverAnimationEnabled = coverAnimationEnabled,
                shuffle = shuffleEnabled,
                repeat = repeatEnabled,
                positionMs = positionMs,
                durationMs = durationMs,
                playbackSpeed = playbackSpeed,
                volume = volume,
                onVolumeChange = onVolumeChange,
                queueTracks = queueTracks,
                queueIndex = queueIndex,
                onSelectQueueItem = onSelectQueueItem,
                onRemoveQueueItem = onRemoveQueueItem,
                onMoveQueueItem = onMoveQueueItem,
                onClearUpcomingQueue = onClearUpcomingQueue,
                onDismiss = { showFullPlayer = false },
                onToggle = onTogglePlayback,
                onPrevious = onPrevious,
                onNext = onNext,
                onShuffle = onToggleShuffle,
                onRepeat = onToggleRepeat,
                onSeek = onSeek,
                onSpeedChange = onSpeedChange,
                spectrumEnabled = spectrumFullPlayerEnabled,
                spectrumHistory = spectrumHistory,
                hapticsEnabled = hapticsEnabled
            )
        }
        }
    }
}

@Composable
private fun ListeningMetricCard(
    title: String,
    value: String,
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    modifier: Modifier = Modifier
) {
    Surface(
        modifier = modifier.heightIn(min = 60.dp),
        color = Panel,
        shape = RoundedCornerShape(16.dp),
        border = androidx.compose.foundation.BorderStroke(1.dp, AccentColor.copy(alpha = 0.24f)),
        shadowElevation = 4.dp
    ) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(9.dp)
        ) {
            Box(
                Modifier.size(30.dp).clip(RoundedCornerShape(10.dp))
                    .background(Brush.linearGradient(listOf(AccentColor.copy(alpha = 0.30f), Violet.copy(alpha = 0.20f)))),
                contentAlignment = Alignment.Center
            ) {
                Icon(icon, contentDescription = null, tint = AccentColor, modifier = Modifier.size(17.dp))
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(title, color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.60f), style = MaterialTheme.typography.labelSmall, maxLines = 1)
                Text(value, color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, maxLines = 1)
            }
        }
    }
}

@Composable
private fun ColumnScope.LibraryScreen(
    playlists: List<PlaylistEntity>,
    tracks: List<TrackEntity>,
    importMessage: String?,
    onPickAudio: () -> Unit,
    onPickFolder: () -> Unit,
    onImportLink: (String) -> Unit,
    onOpenPlaylist: (String) -> Unit,
    onCreatePlaylist: (String) -> Unit,
    onRenamePlaylist: (String, String) -> Unit,
    onPinPlaylist: (String, Boolean) -> Unit,
    onMovePlaylist: (String, Int) -> Unit,
    onDeletePlaylist: (String) -> Unit,
    editingPlaylists: Boolean,
    onPlayTrack: (List<TrackEntity>, Int) -> Unit,
    hapticsEnabled: Boolean,
    miniPlayerVisible: Boolean,
    recentPlayedTracks: List<TrackEntity>,
    weeklyListeningSeconds: Long,
    weeklyTrackStarts: Int,
    showRecentTracks: Boolean,
    showWeeklyStats: Boolean
) {
    val context = LocalContext.current
    var searchQuery by remember { mutableStateOf("") }
    var smartFilter by remember { mutableStateOf("Все") }
    var selectedPlaylistIds by remember { mutableStateOf<Set<String>>(emptySet()) }
    var showBulkDeleteConfirmation by remember { mutableStateOf(false) }
    LaunchedEffect(playlists) {
        selectedPlaylistIds = PlaylistSelection.retainAvailable(
            selectedPlaylistIds,
            playlists.filter { it.id != LibraryIds.FAVORITES }.map { it.id }
        )
    }
    LaunchedEffect(editingPlaylists) {
        if (!editingPlaylists) {
            selectedPlaylistIds = emptySet()
            showBulkDeleteConfirmation = false
        }
    }
    val playablePlaylistIds = remember(tracks) {
        tracks.asSequence().filter { it.isPlayable }.mapTo(mutableSetOf()) { it.playlistId }
    }
    val offlinePlaylistIds = remember(tracks) {
        tracks.asSequence()
            .filter { !it.localUri.isNullOrBlank() || !it.localFilename.isNullOrBlank() }
            .mapTo(mutableSetOf()) { it.playlistId }
    }
    val filteredPlaylists = remember(playlists, playablePlaylistIds, offlinePlaylistIds, searchQuery, smartFilter) {
        val query = searchQuery.trim()
        val searched = if (query.isBlank()) playlists else playlists.filter { it.title.contains(query, ignoreCase = true) }
        when (smartFilter) {
            "С аудио" -> searched.filter { it.id in playablePlaylistIds }
            "Офлайн" -> searched.filter { it.id in offlinePlaylistIds }
            "Без аудио" -> searched.filter { it.id !in playablePlaylistIds }
            else -> searched
        }
    }
    val filteredTracks = remember(tracks, searchQuery) {
        val query = searchQuery.trim()
        if (query.isBlank()) emptyList() else tracks.filter {
            it.title.contains(query, ignoreCase = true) || it.artist.contains(query, ignoreCase = true)
        }.take(40)
    }
    var createDialog by remember { mutableStateOf(false) }
    var newPlaylistTitle by remember { mutableStateOf("") }
    var actionPlaylist by remember { mutableStateOf<PlaylistEntity?>(null) }
    var renameDialog by remember { mutableStateOf(false) }
    var renameTitle by remember { mutableStateOf("") }
    var deleteDialog by remember { mutableStateOf(false) }
    var importLinkDialog by remember { mutableStateOf(false) }
    var playlistLink by remember { mutableStateOf("") }
    val missingVkAccessKey = remember(playlistLink) {
        VkClient().isPlaylistLinkWithoutAccessKey(playlistLink)
    }

    if (importLinkDialog) {
        AlertDialog(
            onDismissRequest = { importLinkDialog = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
            title = { Text("Импорт плейлиста или трека") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Вставь ссылку на публичный плейлист или отдельный трек VK, Яндекс Музыки или Apple Music.", color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Card(colors = CardDefaults.cardColors(containerColor = Panel)) {
                        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text("Импорт плейлиста VK", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                            Text("1. Открой нужный плейлист в приложении VK.\n2. Нажми «Поделиться».\n3. Выбери «Поделиться через…».\n4. В системном меню нажми «Копировать».", color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Text("Нужная ссылка выглядит так:", color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Text("https://vk.ru/audio-192178570_456239073_4c158d1a31d9286725", color = AccentColor)
                        }
                    }
                    OutlinedTextField(
                        value = playlistLink,
                        onValueChange = { playlistLink = it },
                        label = { Text("Ссылка на плейлист или отдельный трек") },
                        placeholder = { Text("vk.ru/id… / audio-… или music.yandex.ru/…") },
                        singleLine = true
                    )
                    if (missingVkAccessKey) {
                        Text(
                            "В этой ссылке VK нет ключа доступа. Обычная кнопка «Копировать ссылку» часто создаёт такой формат. Импорт всё равно будет запущен, но VK может не отдать содержимое без ключа. Скопируй ссылку через «Поделиться» → «Поделиться через…» → «Копировать».",
                            color = Color(0xFFFFC078)
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    onImportLink(playlistLink.trim())
                    playlistLink = ""
                    importLinkDialog = false
                }, enabled = playlistLink.isNotBlank()) { Text("Импортировать") }
            },
            dismissButton = { TextButton(onClick = { importLinkDialog = false }) { Text("Отмена") } }
        )
    }

    if (createDialog) {
        AlertDialog(
            onDismissRequest = { createDialog = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
            title = { Text("Новый плейлист") },
            text = {
                OutlinedTextField(value = newPlaylistTitle, onValueChange = { newPlaylistTitle = it },
                    label = { Text("Название") }, singleLine = true)
            },
            confirmButton = {
                TextButton(onClick = {
                    onCreatePlaylist(newPlaylistTitle)
                    newPlaylistTitle = ""
                    createDialog = false
                }) { Text("Создать") }
            },
            dismissButton = { TextButton(onClick = { createDialog = false }) { Text("Отмена") } }
        )
    }
    if (renameDialog && actionPlaylist != null) {
        AlertDialog(
            onDismissRequest = { renameDialog = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
            title = { Text("Переименовать плейлист") },
            text = {
                OutlinedTextField(value = renameTitle, onValueChange = { renameTitle = it },
                    label = { Text("Название") }, singleLine = true)
            },
            confirmButton = {
                TextButton(onClick = {
                    onRenamePlaylist(actionPlaylist!!.id, renameTitle)
                    renameDialog = false
                    actionPlaylist = null
                }, enabled = renameTitle.isNotBlank()) { Text("Сохранить") }
            },
            dismissButton = { TextButton(onClick = { renameDialog = false }) { Text("Отмена") } }
        )
    }
    if (deleteDialog && actionPlaylist != null) {
        AlertDialog(
            onDismissRequest = { deleteDialog = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
            title = { Text("Удалить плейлист?") },
            text = { Text("«${actionPlaylist!!.title}» и все его записи будут удалены из библиотеки.") },
            confirmButton = {
                TextButton(onClick = {
                    onDeletePlaylist(actionPlaylist!!.id)
                    deleteDialog = false
                    actionPlaylist = null
                }) { Text("Удалить", color = AccentColor) }
            },
            dismissButton = { TextButton(onClick = { deleteDialog = false }) { Text("Отмена") } }
        )
    }

    if (playlists.isNotEmpty()) {
        IosSearchField(
            value = searchQuery,
            onValueChange = { searchQuery = it },
            placeholder = "Треки и плейлисты",
            modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp)
        )
    }
    if (playlists.isNotEmpty() && searchQuery.isBlank()) {
        Row(
            Modifier.fillMaxWidth().padding(bottom = 9.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            listOf("Все", "С аудио", "Офлайн", "Без аудио").forEach { filter ->
                val selectedFilter = smartFilter == filter
                Box(
                    Modifier.weight(1f)
                        .clip(RoundedCornerShape(50))
                        .background(if (selectedFilter) AccentColor.copy(alpha = 0.22f) else Color.White.copy(alpha = 0.055f))
                        .border(1.dp, if (selectedFilter) AccentColor.copy(alpha = 0.55f) else Color.White.copy(alpha = 0.09f), RoundedCornerShape(50))
                        .hapticClickable(hapticsEnabled = hapticsEnabled) { smartFilter = filter }
                        .padding(horizontal = 6.dp, vertical = 5.dp),
                    contentAlignment = Alignment.Center
                ) {
                    Text(filter, color = if (selectedFilter) Color.White else Color.White.copy(alpha = 0.72f),
                        style = MaterialTheme.typography.labelSmall, maxLines = 1, softWrap = false,
                        textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                        fontWeight = if (selectedFilter) FontWeight.SemiBold else FontWeight.Normal)
                }
            }
        }
        if (showWeeklyStats) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                ListeningMetricCard(
                    title = "ВРЕМЯ ЗА 7 ДНЕЙ",
                    value = formatLibraryDuration(weeklyListeningSeconds * 1_000L),
                    icon = Icons.Default.LibraryMusic,
                    modifier = Modifier.weight(1f)
                )
                ListeningMetricCard(
                    title = "ЗАПУСКИ ТРЕКОВ",
                    value = weeklyTrackStarts.toString(),
                    icon = Icons.Default.QueueMusic,
                    modifier = Modifier.weight(1f)
                )
            }
        }
        if (showRecentTracks && recentPlayedTracks.isNotEmpty()) {
            Text("Недавно прослушанное", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold,
                style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 5.dp, bottom = 2.dp))
            Row(
                Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(7.dp)
            ) {
                recentPlayedTracks.take(8).forEach { track ->
                    Column(
                        Modifier.width(64.dp).clip(RoundedCornerShape(12.dp))
                            .background(Brush.linearGradient(listOf(Color.White.copy(alpha = 0.085f), Color.White.copy(alpha = 0.025f))))
                            .border(1.dp, Color.White.copy(alpha = 0.075f), RoundedCornerShape(13.dp))
                            .hapticClickable(hapticsEnabled = hapticsEnabled) { onPlayTrack(listOf(track), 0) }
                            .padding(5.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp)
                    ) {
                        TrackArtwork(
                            track.coverPath?.let { Uri.fromFile(File(it)).toString() } ?: track.coverUrl,
                            Modifier.size(52.dp).clip(RoundedCornerShape(8.dp))
                        )
                        Text(track.title, color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.labelSmall,
                            fontWeight = FontWeight.SemiBold, maxLines = 1)
                        Text(track.artist, color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.58f), style = MaterialTheme.typography.labelSmall, maxLines = 1)
                    }
                }
            }
        }
    }
    if (playlists.isEmpty()) {
        Column(
            Modifier.weight(1f).fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center
        ) {
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                Box(
                    Modifier.align(Alignment.TopCenter).padding(top = 12.dp).size(190.dp)
                        .background(
                            Brush.radialGradient(listOf(AccentColor.copy(alpha = 0.22f), Violet.copy(alpha = 0.10f), Color.Transparent)),
                            CircleShape
                        )
                )
                Card(
                    colors = CardDefaults.cardColors(containerColor = Panel.copy(alpha = 0.78f)),
                    shape = RoundedCornerShape(28.dp),
                    modifier = Modifier.fillMaxWidth()
                        .border(
                            1.dp,
                            Brush.linearGradient(listOf(AccentColor.copy(alpha = 0.34f), Color.White.copy(alpha = 0.10f), Violet.copy(alpha = 0.24f))),
                            RoundedCornerShape(28.dp)
                        )
                ) {
                    Column(
                        Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 24.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(11.dp)
                    ) {
                        Box(
                            Modifier.padding(bottom = 4.dp).size(112.dp)
                                .clip(RoundedCornerShape(34.dp))
                                .background(
                                    Brush.linearGradient(listOf(Color.White.copy(alpha = 0.13f), AccentColor.copy(alpha = 0.12f), Violet.copy(alpha = 0.08f)))
                                )
                                .border(1.dp, AccentColor.copy(alpha = 0.34f), RoundedCornerShape(34.dp)),
                            contentAlignment = Alignment.Center
                        ) {
                            Icon(Icons.Default.LibraryMusic, null, tint = AccentColor, modifier = Modifier.size(48.dp))
                        }
                        Text(
                            "Твоя музыка начинается здесь",
                            color = MaterialTheme.colorScheme.onBackground,
                            style = MaterialTheme.typography.titleLarge,
                            fontWeight = FontWeight.Bold,
                            textAlign = TextAlign.Center
                        )
                        Text(
                            "Создай свою библиотеку: перенеси плейлист по ссылке или добавь музыку с устройства.",
                            color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.68f),
                            style = MaterialTheme.typography.bodyMedium,
                            textAlign = TextAlign.Center
                        )
                        Spacer(Modifier.height(5.dp))
                        Button(
                            onClick = { importLinkDialog = true },
                            modifier = Modifier.fillMaxWidth().height(50.dp)
                        ) {
                            Text("Импортировать по ссылке", fontWeight = FontWeight.SemiBold)
                        }
                        OutlinedButton(
                            onClick = onPickAudio,
                            modifier = Modifier.fillMaxWidth().height(48.dp)
                        ) { Text("Добавить аудиофайлы") }
                        OutlinedButton(
                            onClick = onPickFolder,
                            modifier = Modifier.fillMaxWidth().height(48.dp)
                        ) { Text("Импортировать папку с музыкой") }
                        TextButton(onClick = { createDialog = true }) {
                            Text("Создать пустой плейлист", color = AccentColor)
                        }
                        OperationStatus(importMessage)
                    }
                }
            }
        }

    } else {
        if (searchQuery.isNotBlank()) {
            LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp), contentPadding = PaddingValues(bottom = if (miniPlayerVisible) 116.dp else 18.dp)) {
                if (filteredPlaylists.isNotEmpty()) {
                    item { Text("Плейлисты", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 4.dp)) }
                    items(filteredPlaylists, key = { it.id }) { playlist ->
                        val cover = playlist.customCoverPath?.let { Uri.fromFile(File(it)).toString() }
                            ?: playlist.coverUrl
                            ?: tracks.firstOrNull { it.playlistId == playlist.id }?.let { it.coverPath?.let { path -> Uri.fromFile(File(path)).toString() } ?: it.coverUrl }
                        Row(
                            Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp))
                                .background(Color.White.copy(alpha = 0.045f))
                                .hapticClickable(hapticsEnabled = hapticsEnabled) { onOpenPlaylist(playlist.id) }
                                .padding(8.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            TrackArtwork(cover, Modifier.size(52.dp).clip(RoundedCornerShape(10.dp)))
                            Column(Modifier.weight(1f).padding(horizontal = 11.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text(playlist.title, color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold, maxLines = 1)
                                Text("${tracks.count { it.playlistId == playlist.id }} треков", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                            }
                            Icon(Icons.Default.ArrowBack, null, tint = Color.LightGray, modifier = Modifier.graphicsLayer(rotationZ = 180f).size(18.dp))
                        }
                    }
                }
                if (filteredTracks.isNotEmpty()) {
                    item { Text("Треки", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 8.dp)) }
                    items(filteredTracks, key = { "search-${it.id}" }) { track ->
                        Row(
                            Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp))
                                .background(Color.White.copy(alpha = 0.045f))
                                .hapticClickable(hapticsEnabled = hapticsEnabled) {
                                    val sourceTracks = tracks.filter { it.playlistId == track.playlistId }.sortedBy { it.sortOrder }
                                    val index = sourceTracks.indexOfFirst { it.id == track.id }
                                    if (index >= 0) onPlayTrack(sourceTracks, index)
                                }.padding(9.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            TrackArtwork(track.coverPath?.let { Uri.fromFile(File(it)).toString() } ?: track.coverUrl, Modifier.size(46.dp).clip(RoundedCornerShape(9.dp)))
                            Column(Modifier.weight(1f).padding(horizontal = 11.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                Text(track.title, color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold, maxLines = 1)
                                Text(track.artist, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall, maxLines = 1)
                                Text(playlists.firstOrNull { it.id == track.playlistId }?.title ?: "Медиатека", color = AccentColor, style = MaterialTheme.typography.labelSmall, maxLines = 1)
                            }
                            Icon(Icons.Default.PlayArrow, "Воспроизвести", tint = AccentColor)
                        }
                    }
                }
                if (filteredPlaylists.isEmpty() && filteredTracks.isEmpty()) {
                    item { Text("Ничего не найдено", color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.fillMaxWidth().padding(top = 36.dp), textAlign = TextAlign.Center) }
                }
            }
        } else {
            val uniqueTracks = tracks.distinctBy { it.id }
            val totalDuration = uniqueTracks.sumOf { it.durationMs.coerceAtLeast(0L) }
            Column(Modifier.weight(1f)) {
                if (editingPlaylists) {
                    Row(
                        Modifier.fillMaxWidth().padding(bottom = 10.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text("Выбрано: ${selectedPlaylistIds.size}", color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.72f),
                            style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f))
                        val selectableIds = filteredPlaylists.filter { it.id != LibraryIds.FAVORITES }.map { it.id }
                        val selectedPlaylists = playlists.filter { it.id in selectedPlaylistIds && it.id != LibraryIds.FAVORITES }
                        val shouldPinSelected = PlaylistSelection.targetPinnedState(selectedPlaylists.map { it.isPinned }) ?: false
                        TextButton(onClick = {
                            selectedPlaylistIds = PlaylistSelection.toggleAll(selectedPlaylistIds, selectableIds)
                        }) {
                            Text(if (selectableIds.isNotEmpty() && selectedPlaylistIds.containsAll(selectableIds)) "Снять" else "Выбрать все")
                        }
                        TextButton(
                            onClick = {
                                selectedPlaylists.forEach { onPinPlaylist(it.id, shouldPinSelected) }
                            },
                            enabled = selectedPlaylists.isNotEmpty()
                        ) {
                            Text(if (shouldPinSelected) "Закрепить" else "Открепить")
                        }
                        IconButton(
                            onClick = { showBulkDeleteConfirmation = true },
                            enabled = selectedPlaylistIds.isNotEmpty()
                        ) {
                            Icon(Icons.Default.DeleteOutline, "Удалить выбранные плейлисты",
                                tint = if (selectedPlaylistIds.isNotEmpty()) Color(0xFFFF8297) else Color.Gray)
                        }
                    }
                } else {
                    Text(
                        "Плейлистов: ${playlists.size} · ${uniqueTracks.size} треков" + if (totalDuration > 0) " · ${formatLibraryDuration(totalDuration)}" else "",
                        color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.58f), style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(start = 4.dp, bottom = 10.dp)
                    )
                }
                LazyVerticalGrid(
                    columns = GridCells.Fixed(2),
                    modifier = Modifier.fillMaxWidth().weight(1f),
                    contentPadding = PaddingValues(bottom = if (miniPlayerVisible) 116.dp else 18.dp),
                    horizontalArrangement = Arrangement.spacedBy(16.dp),
                    verticalArrangement = Arrangement.spacedBy(22.dp)
                ) {
                    gridItems(filteredPlaylists, key = { it.id }) { playlist ->
                        val playlistTracks = tracks.filter { it.playlistId == playlist.id }.sortedBy { it.sortOrder }
                        val playableTracks = playlistTracks.filter { it.isPlayable }
                        val firstTrack = playlistTracks.firstOrNull()
                        val cover = playlist.customCoverPath?.let { Uri.fromFile(File(it)).toString() }
                            ?: playlist.coverUrl
                            ?: firstTrack?.let { it.coverPath?.let { path -> Uri.fromFile(File(path)).toString() } ?: it.coverUrl }
                        val sourceLabel = when {
                            playlist.sourceUrl?.contains("music.yandex", ignoreCase = true) == true -> "Яндекс"
                            playlist.sourceUrl?.contains("apple.com", ignoreCase = true) == true -> "Apple Music"
                            playlist.sourceUrl?.contains("spotify", ignoreCase = true) == true -> "Spotify"
                            playlist.sourceUrl != null -> "VK"
                            else -> "Медиатека"
                        }
                        var menuExpanded by remember(playlist.id) { mutableStateOf(false) }
                        Column(Modifier.fillMaxWidth()) {
                            Box(
                                Modifier.fillMaxWidth().aspectRatio(1f)
                                    .clip(RoundedCornerShape(18.dp))
                                    .border(1.dp, Color.White.copy(alpha = 0.15f), RoundedCornerShape(18.dp))
                            ) {
                                TrackArtwork(
                                    cover,
                                    Modifier.fillMaxSize()
                                        .hapticClickable(hapticsEnabled = hapticsEnabled) { onOpenPlaylist(playlist.id) }
                                )
                                Box(
                                    Modifier.fillMaxSize().background(
                                        Brush.verticalGradient(
                                            0f to Color.Transparent,
                                            0.48f to Color.Transparent,
                                            1f to Color.Black.copy(alpha = 0.56f)
                                        )
                                    )
                                )
                                if (editingPlaylists && playlist.id != LibraryIds.FAVORITES) {
                                    IconButton(
                                        onClick = {
                                            selectedPlaylistIds = PlaylistSelection.toggle(selectedPlaylistIds, playlist.id)
                                        },
                                        modifier = Modifier.align(Alignment.TopStart).padding(7.dp).size(34.dp)
                                            .clip(CircleShape)
                                            .background(Night.copy(alpha = 0.85f))
                                            .border(1.dp, AccentColor.copy(alpha = 0.48f), CircleShape)
                                    ) {
                                        Icon(
                                            if (playlist.id in selectedPlaylistIds) Icons.Default.CheckCircle else Icons.Default.RadioButtonUnchecked,
                                            contentDescription = if (playlist.id in selectedPlaylistIds) "Снять выбор" else "Выбрать плейлист",
                                            tint = if (playlist.id in selectedPlaylistIds) AccentColor else Color.White,
                                            modifier = Modifier.size(20.dp)
                                        )
                                    }
                                }
                                if (playlist.isPinned) {
                                    Box(
                                        Modifier.align(Alignment.TopEnd).padding(8.dp).size(28.dp)
                                            .clip(CircleShape).background(Color.Black.copy(alpha = 0.42f))
                                            .border(1.dp, Color.White.copy(alpha = 0.12f), CircleShape),
                                        contentAlignment = Alignment.Center
                                    ) {
                                        Icon(Icons.Default.PushPin, "Закреплённый плейлист", tint = Color.White, modifier = Modifier.size(14.dp))
                                    }
                                }
                                Box(
                                    Modifier.align(Alignment.BottomStart).padding(8.dp)
                                        .size(38.dp).clip(CircleShape)
                                        .background(Brush.linearGradient(listOf(AccentColor, Violet)))
                                        .border(1.dp, Color.White.copy(alpha = 0.28f), CircleShape)
                                        .hapticClickable(
                                            enabled = playableTracks.isNotEmpty(),
                                            hapticsEnabled = hapticsEnabled
                                        ) { onPlayTrack(playableTracks, 0) },
                                    contentAlignment = Alignment.Center
                                ) {
                                    Icon(
                                        Icons.Default.PlayArrow,
                                        contentDescription = if (playableTracks.isNotEmpty()) "Играть плейлист" else "Нет доступных треков",
                                        tint = if (playableTracks.isNotEmpty()) Color.White else Color.White.copy(alpha = 0.45f),
                                        modifier = Modifier.size(23.dp)
                                    )
                                }
                                Box(Modifier.align(Alignment.BottomEnd).padding(6.dp)) {
                                    IconButton(
                                        onClick = { menuExpanded = true },
                                        modifier = Modifier.size(34.dp).clip(CircleShape)
                                            .background(Color.Black.copy(alpha = 0.48f))
                                            .border(1.dp, Color.White.copy(alpha = 0.12f), CircleShape)
                                    ) { Icon(Icons.Default.MoreHoriz, "Действия с плейлистом", tint = Color.White, modifier = Modifier.size(19.dp)) }
                                    DropdownMenu(expanded = menuExpanded, onDismissRequest = { menuExpanded = false }) {
                                        if (playlist.id != LibraryIds.FAVORITES) {
                                            DropdownMenuItem(text = { Text(if (playlist.isPinned) "Открепить" else "Закрепить") }, onClick = { onPinPlaylist(playlist.id, !playlist.isPinned); menuExpanded = false })
                                            DropdownMenuItem(text = { Text("Переместить выше") }, onClick = { onMovePlaylist(playlist.id, -1); menuExpanded = false })
                                            DropdownMenuItem(text = { Text("Переместить ниже") }, onClick = { onMovePlaylist(playlist.id, 1); menuExpanded = false })
                                        }
                                        playlist.sourceUrl?.takeIf { it.startsWith("spotify:playlist:") }?.let { source ->
                                            val playlistId = source.substringAfterLast(":")
                                            DropdownMenuItem(text = { Text("Открыть в Spotify") }, onClick = {
                                                spotifyPlaylistWebUrl(playlistId)?.let { url ->
                                                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                                                }
                                                menuExpanded = false
                                            })
                                        }
                                        DropdownMenuItem(text = { Text("Название и обложка") }, onClick = { actionPlaylist = playlist; renameTitle = playlist.title; renameDialog = true; menuExpanded = false })
                                        if (playlist.id != LibraryIds.FAVORITES) {
                                            DropdownMenuItem(text = { Text("Удалить", color = Color(0xFFFF8297)) }, onClick = { actionPlaylist = playlist; deleteDialog = true; menuExpanded = false })
                                        }
                                    }
                                }
                                        if (editingPlaylists && playlist.id != LibraryIds.FAVORITES) {
                                    val position = filteredPlaylists.indexOfFirst { it.id == playlist.id }
                                    Row(
                                        Modifier.align(Alignment.TopStart).padding(6.dp)
                                            .clip(RoundedCornerShape(12.dp))
                                            .background(Night.copy(alpha = 0.85f))
                                            .border(1.dp, AccentColor.copy(alpha = 0.38f), RoundedCornerShape(12.dp))
                                            .padding(horizontal = 2.dp, vertical = 1.dp),
                                        verticalAlignment = Alignment.CenterVertically
                                    ) {
                                        TextButton(
                                            onClick = { actionPlaylist = playlist; renameTitle = playlist.title; renameDialog = true },
                                            contentPadding = PaddingValues(horizontal = 7.dp, vertical = 0.dp),
                                            modifier = Modifier.height(30.dp)
                                        ) { Icon(Icons.Default.Edit, "Переименовать", tint = Color.White, modifier = Modifier.size(15.dp)) }
                                        TextButton(
                                            onClick = { onMovePlaylist(playlist.id, -1) },
                                            enabled = position > 0 && filteredPlaylists.getOrNull(position - 1)?.isPinned == playlist.isPinned,
                                            contentPadding = PaddingValues(horizontal = 5.dp, vertical = 0.dp),
                                            modifier = Modifier.height(30.dp)
                                        ) { Text("↑", color = MaterialTheme.colorScheme.onBackground) }
                                        TextButton(
                                            onClick = { onMovePlaylist(playlist.id, 1) },
                                            enabled = position in 0 until filteredPlaylists.lastIndex && filteredPlaylists.getOrNull(position + 1)?.isPinned == playlist.isPinned,
                                            contentPadding = PaddingValues(horizontal = 5.dp, vertical = 0.dp),
                                            modifier = Modifier.height(30.dp)
                                        ) { Text("↓", color = MaterialTheme.colorScheme.onBackground) }
                                        TextButton(
                                            onClick = { actionPlaylist = playlist; deleteDialog = true },
                                            contentPadding = PaddingValues(horizontal = 5.dp, vertical = 0.dp),
                                            modifier = Modifier.height(30.dp)
                                        ) { Icon(Icons.Default.DeleteOutline, "Удалить", tint = Color(0xFFFF8297), modifier = Modifier.size(16.dp)) }
                                    }
                                }
                            }
                            Text(playlist.title, color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold,
                                maxLines = 2, modifier = Modifier.fillMaxWidth().padding(top = 8.dp))
                            Row(
                                Modifier.fillMaxWidth().padding(top = 3.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Text(
                                    "${playlistTracks.size} треков",
                                    color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.62f),
                                    style = MaterialTheme.typography.labelSmall,
                                    maxLines = 1
                                )
                                Spacer(Modifier.weight(1f))
                                Text(
                                    sourceLabel,
                                    color = AccentColor.copy(alpha = 0.92f),
                                    style = MaterialTheme.typography.labelSmall,
                                    maxLines = 1
                                )
                            }
                        }
                    }
                }
            }
        }
        if (showBulkDeleteConfirmation) {
            AlertDialog(
                onDismissRequest = { showBulkDeleteConfirmation = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
                title = { Text("Удалить выбранные плейлисты?") },
                text = { Text("Будут удалены плейлисты и принадлежащие им локальные файлы. Избранное не затрагивается.") },
                confirmButton = {
                    TextButton(onClick = {
                        selectedPlaylistIds.toList().forEach(onDeletePlaylist)
                        selectedPlaylistIds = emptySet()
                        showBulkDeleteConfirmation = false
                    }) { Text("Удалить ${selectedPlaylistIds.size}", color = Color(0xFFFF8297)) }
                },
                dismissButton = {
                    TextButton(onClick = { showBulkDeleteConfirmation = false }) { Text("Отмена") }
                }
            )
        }
        OperationStatus(importMessage, Modifier.padding(vertical = 8.dp))
        actionPlaylist?.let { playlist ->
            if (!renameDialog && !deleteDialog) {
                AlertDialog(
                    onDismissRequest = { actionPlaylist = null },
                containerColor = Panel,
                tonalElevation = 0.dp,
                    title = { Text(playlist.title) },
                    text = {
                        val index = playlists.indexOfFirst { it.id == playlist.id }
                        val previous = playlists.getOrNull(index - 1)
                        val next = playlists.getOrNull(index + 1)
                        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text("Управление плейлистом")
                            if (playlist.id != LibraryIds.FAVORITES) {
                                TextButton(onClick = {
                                    onPinPlaylist(playlist.id, !playlist.isPinned)
                                    actionPlaylist = null
                                }) {
                                    Text(if (playlist.isPinned) "Открепить от начала" else "Закрепить вверху")
                                }
                                Row {
                                    TextButton(
                                        onClick = { onMovePlaylist(playlist.id, -1); actionPlaylist = null },
                                        enabled = previous != null && previous.id != LibraryIds.FAVORITES && previous.isPinned == playlist.isPinned
                                    ) { Text("↑ Выше") }
                                    TextButton(
                                        onClick = { onMovePlaylist(playlist.id, 1); actionPlaylist = null },
                                        enabled = next != null && next.id != LibraryIds.FAVORITES && next.isPinned == playlist.isPinned
                                    ) { Text("↓ Ниже") }
                                }
                            }
                        }
                    },
                    confirmButton = {
                        TextButton(onClick = {
                            renameTitle = playlist.title
                            renameDialog = true
                        }, enabled = playlist.id != LibraryIds.FAVORITES) { Text("Переименовать") }
                    },
                    dismissButton = {
                        Row {
                            TextButton(onClick = { deleteDialog = true }, enabled = playlist.id != LibraryIds.FAVORITES) { Text("Удалить", color = AccentColor) }
                            TextButton(onClick = { actionPlaylist = null }) { Text("Закрыть") }
                        }
                    }
                )
            }
        }
    }
}

@Composable
private fun ColumnScope.PlaylistDetailScreen(
    title: String,
    currentPlaylistId: String?,
    playlists: List<PlaylistEntity>,
    tracks: List<TrackEntity>,
    favoriteKeys: Set<String>,
    importMessage: String?,
    onSharePlaylist: (String, List<TrackEntity>) -> Unit,
    onPlayTrack: (List<TrackEntity>, Int) -> Unit,
    onDeleteTrack: (String) -> Unit,
    onDownloadTrack: (TrackEntity) -> Unit,
    onRemoveOffline: (TrackEntity) -> Unit,
    onDownloadPlaylist: (String) -> Unit,
    onClearPlaylistOffline: (String) -> Unit,
    offlineBatchRunning: Boolean,
    offlineBatchPlaylistId: String?,
    offlineBatchProcessed: Int,
    offlineBatchTotal: Int,
    offlineBatchCurrent: String,
    offlineBatchMessage: String?,
    onCancelOfflineDownload: () -> Unit,
    onToggleFavorite: (TrackEntity) -> Unit,
    onEditTrack: (TrackEntity, String, String) -> Unit,
    onLinkVkAudio: (TrackEntity, String) -> Unit,
    onPickTrackAudio: (TrackEntity) -> Unit,
    onUnlinkLocalAudio: (TrackEntity) -> Unit,
    onTransferTracks: (List<TrackEntity>, String, Boolean) -> Unit,
    onReorderTrack: (TrackEntity, Int) -> Unit,
    onPlayNext: (TrackEntity) -> Unit,
    onRefreshPlaylist: (String) -> Unit,
    sourceUrl: String?,
    removeMissingOnSync: Boolean,
    onToggleRemoveMissing: (String, Boolean) -> Unit,
    playingTrackId: String?,
    isPlaying: Boolean,
    spectrumEnabled: Boolean,
    spectrumHistory: List<List<Float>>,
    hapticsEnabled: Boolean,
    miniPlayerVisible: Boolean
) {
    var editingTrack by remember { mutableStateOf<TrackEntity?>(null) }
    var showClearPlaylistOfflineDialog by remember { mutableStateOf(false) }
    var selectionMode by remember { mutableStateOf(false) }
    var showPlaylistMenu by remember { mutableStateOf(false) }
    var selectedTrackIds by remember { mutableStateOf(setOf<String>()) }
    var transferMove by remember { mutableStateOf(false) }
    var showTransferDialog by remember { mutableStateOf(false) }
    var detailMessage by remember { mutableStateOf<String?>(null) }
    val context = LocalContext.current
    var editedTitle by remember { mutableStateOf("") }
    var editedArtist by remember { mutableStateOf("") }
    var showVkLinkDialog by remember { mutableStateOf(false) }
    var vkAudioLink by remember { mutableStateOf("") }
    var searchQuery by remember { mutableStateOf("") }
    var sortMode by remember { mutableStateOf("Добавлены") }
    val visibleTracks = remember(tracks, searchQuery, sortMode) {
        val query = searchQuery.trim()
        val filtered = if (query.isEmpty()) tracks else tracks.filter {
            it.title.contains(query, ignoreCase = true) || it.artist.contains(query, ignoreCase = true)
        }
        when (sortMode) {
            "Название" -> filtered.sortedBy { it.title.lowercase() }
            "Исполнитель" -> filtered.sortedBy { it.artist.lowercase() }
            "Длительность" -> filtered.sortedBy { it.durationMs }
            else -> filtered.sortedBy { it.sortOrder }
        }
    }
    if (showClearPlaylistOfflineDialog) {
        AlertDialog(
            onDismissRequest = { showClearPlaylistOfflineDialog = false },
            containerColor = Panel,
            tonalElevation = 0.dp,
            title = { Text("Удалить офлайн-копии?") },
            text = { Text("Скачанные файлы этого плейлиста будут удалены, если на них не ссылаются другие треки библиотеки. Сами композиции останутся в плейлисте.") },
            confirmButton = {
                TextButton(onClick = {
                    currentPlaylistId?.let(onClearPlaylistOffline)
                    showClearPlaylistOfflineDialog = false
                }) { Text("Удалить", color = Color(0xFFFF8297)) }
            },
            dismissButton = { TextButton(onClick = { showClearPlaylistOfflineDialog = false }) { Text("Отмена") } }
        )
    }
    if (showTransferDialog) {
        AlertDialog(
            onDismissRequest = { showTransferDialog = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
            title = { Text(if (transferMove) "Переместить в плейлист" else "Скопировать в плейлист") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    playlists.filter { !transferMove || it.id != currentPlaylistId }.forEach { playlist ->
                        TextButton(onClick = {
                            onTransferTracks(tracks.filter { it.id in selectedTrackIds }, playlist.id, transferMove)
                            selectedTrackIds = emptySet()
                            selectionMode = false
                            showTransferDialog = false
                        }) {
                            Text(playlist.title, color = MaterialTheme.colorScheme.onBackground)
                        }
                    }
                    if (playlists.none { !transferMove || it.id != currentPlaylistId }) {
                        Text("Нет других плейлистов", color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            },
            confirmButton = { TextButton(onClick = { showTransferDialog = false }) { Text("Закрыть") } }
        )
    }
    editingTrack?.let { track ->
        AlertDialog(
            onDismissRequest = { editingTrack = null },
                containerColor = Panel,
                tonalElevation = 0.dp,
            title = { Text("Изменить информацию о треке") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    OutlinedTextField(value = editedTitle, onValueChange = { editedTitle = it }, label = { Text("Название") }, singleLine = true)
                    OutlinedTextField(value = editedArtist, onValueChange = { editedArtist = it }, label = { Text("Исполнитель") }, singleLine = true)
                    if (track.source != TrackSource.APPLE_MUSIC) {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            TextButton(onClick = { vkAudioLink = ""; showVkLinkDialog = true }) { Text("Привязать VK", color = AccentColor) }
                            TextButton(onClick = { onPickTrackAudio(track) }) { Text("Локальный файл", color = AccentColor) }
                        }
                        if (!track.localUri.isNullOrBlank() && !track.offlineDownload) {
                            TextButton(onClick = { onUnlinkLocalAudio(track); editingTrack = null }) {
                                Text("Отвязать локальный файл", color = Color(0xFFFF8B9A))
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { onEditTrack(track, editedTitle, editedArtist); editingTrack = null }, enabled = editedTitle.isNotBlank() && editedArtist.isNotBlank()) { Text("Сохранить") }
            },
            dismissButton = { TextButton(onClick = { editingTrack = null }) { Text("Отмена") } }
        )
    }
    if (showVkLinkDialog) {
        AlertDialog(
            onDismissRequest = { showVkLinkDialog = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
            title = { Text("Привязать аудио VK") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Вставь ссылку на отдельную аудиозапись VK. Название и исполнитель сохранятся.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    OutlinedTextField(
                        value = vkAudioLink,
                        onValueChange = { vkAudioLink = it },
                        label = { Text("Ссылка VK") },
                        placeholder = { Text("https://vk.ru/audio-123_456_...") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    editingTrack?.let { onLinkVkAudio(it, vkAudioLink.trim()) }
                    showVkLinkDialog = false
                    editingTrack = null
                }, enabled = vkAudioLink.isNotBlank()) { Text("Привязать") }
            },
            dismissButton = { TextButton(onClick = { showVkLinkDialog = false }) { Text("Отмена") } }
        )
    }
    Column(Modifier.weight(1f)) {
        val playlistEntity = playlists.firstOrNull { it.id == currentPlaylistId }
        val coverTrack = tracks.firstOrNull()
        val playlistArtwork = playlistEntity?.customCoverPath?.let { Uri.fromFile(File(it)).toString() }
            ?: playlistEntity?.coverUrl
            ?: coverTrack?.let { it.coverPath?.let { path -> Uri.fromFile(File(path)).toString() } ?: it.coverUrl }
        val playableTracks = remember(tracks) { tracks.filter { it.isPlayable } }
        Column(Modifier.fillMaxWidth().padding(top = 0.dp, bottom = 5.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(3.dp)) {
            TrackArtwork(playlistArtwork, Modifier.size(76.dp).clip(RoundedCornerShape(14.dp)).border(1.dp, Color.White.copy(alpha = 0.13f), RoundedCornerShape(14.dp)))
            Text(title, color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.Bold, maxLines = 1, textAlign = TextAlign.Center)
            Text("${tracks.size} треков", color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.58f), style = MaterialTheme.typography.labelSmall)
            Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.Center, verticalAlignment = Alignment.CenterVertically) {
                Surface(color = Color.Transparent, shape = CircleShape, modifier = Modifier.clip(CircleShape).background(Brush.horizontalGradient(listOf(AccentColor, Violet))).hapticClickable(enabled = playableTracks.isNotEmpty(), hapticsEnabled = hapticsEnabled) { if (playableTracks.isNotEmpty()) onPlayTrack(playableTracks, 0) }) {
                    Text("▶  Играть", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(horizontal = 17.dp, vertical = 9.dp))
                }
                Spacer(Modifier.width(10.dp))
                Surface(color = Color.White.copy(alpha = 0.09f), shape = CircleShape, modifier = Modifier.clip(CircleShape).border(1.dp, Color.White.copy(alpha = 0.10f), CircleShape).hapticClickable(enabled = playableTracks.isNotEmpty(), hapticsEnabled = hapticsEnabled) { if (playableTracks.isNotEmpty()) onPlayTrack(playableTracks, playableTracks.indices.random()) }) {
                    Text("⤨  Перемешать", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(horizontal = 15.dp, vertical = 9.dp))
                }
                Spacer(Modifier.width(6.dp))
                Box {
                    IconButton(onClick = { showPlaylistMenu = true }, modifier = Modifier.size(40.dp)) {
                        Icon(Icons.Default.MoreHoriz, "Настройки плейлиста", tint = Color.White, modifier = Modifier.size(25.dp))
                    }
                    DropdownMenu(expanded = showPlaylistMenu, onDismissRequest = { showPlaylistMenu = false }) {
                        DropdownMenuItem(text = { Text("Поделиться плейлистом") }, onClick = { onSharePlaylist(title, tracks); showPlaylistMenu = false })
                        if (!sourceUrl.isNullOrBlank()) {
                            DropdownMenuItem(text = { Text("Обновить из источника") }, onClick = { onRefreshPlaylist(currentPlaylistId.orEmpty()); showPlaylistMenu = false })
                            DropdownMenuItem(text = { Text(if (removeMissingOnSync) "Не удалять пропавшие треки" else "Удалять пропавшие треки") }, onClick = {
                                onToggleRemoveMissing(currentPlaylistId.orEmpty(), !removeMissingOnSync)
                                showPlaylistMenu = false
                            })
                        }
                        DropdownMenuItem(text = { Text(if (selectionMode) "Завершить выбор" else "Выбрать треки") }, onClick = {
                            selectionMode = !selectionMode
                            selectedTrackIds = emptySet()
                            showPlaylistMenu = false
                        })
                        DropdownMenuItem(text = { Text("Сортировка: $sortMode") }, onClick = {
                            sortMode = when (sortMode) {
                                "Добавлены" -> "Название"
                                "Название" -> "Исполнитель"
                                "Исполнитель" -> "Длительность"
                                else -> "Добавлены"
                            }
                            showPlaylistMenu = false
                        })
                    }
                }
            }
        }
        val downloadableTracks = tracks.filter {
            it.source in setOf(TrackSource.VK, TrackSource.YANDEX) &&
                (it.offlineDownload || it.localUri.isNullOrBlank())
        }
        if (downloadableTracks.isNotEmpty()) {
            val downloadedCount = downloadableTracks.count { it.offlineDownload }
            val totalDownloads = downloadableTracks.size
            val isThisPlaylistDownloading = offlineBatchRunning && offlineBatchPlaylistId == currentPlaylistId
            Surface(
                color = Panel.copy(alpha = 0.72f),
                shape = RoundedCornerShape(15.dp),
                modifier = Modifier.fillMaxWidth()
                    .background(Brush.linearGradient(listOf(Color.White.copy(alpha = 0.045f), AccentColor.copy(alpha = 0.055f), Violet.copy(alpha = 0.035f))), RoundedCornerShape(15.dp))
                    .border(1.dp, Brush.linearGradient(listOf(AccentColor.copy(alpha = 0.28f), Color.White.copy(alpha = 0.08f))), RoundedCornerShape(15.dp))
            ) {
                Column(Modifier.padding(horizontal = 11.dp, vertical = 9.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
                        Box(Modifier.size(34.dp).clip(RoundedCornerShape(10.dp)).background(Brush.linearGradient(listOf(AccentColor.copy(alpha = 0.28f), Violet.copy(alpha = 0.16f)))), contentAlignment = Alignment.Center) {
                            Icon(Icons.Default.Download, null, tint = AccentColor, modifier = Modifier.size(18.dp))
                        }
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                            Text("Офлайн-доступ", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
                            Text("$downloadedCount из $totalDownloads треков скачано", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                        }
                        if (downloadedCount == totalDownloads) {
                            Text("Готово", color = Color(0xFF82DDAA), style = MaterialTheme.typography.labelSmall)
                        } else {
                            Text("${(downloadedCount * 100 / totalDownloads)}%", color = AccentColor, style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.Bold)
                        }
                        IconButton(
                            onClick = { showClearPlaylistOfflineDialog = true },
                            enabled = downloadedCount > 0 && !isThisPlaylistDownloading,
                            modifier = Modifier.size(34.dp)
                                .clip(RoundedCornerShape(10.dp))
                                .background(Color(0x22FF6B83))
                        ) {
                            Icon(Icons.Default.DeleteOutline, contentDescription = "Удалить офлайн-копии плейлиста",
                                tint = if (downloadedCount > 0 && !isThisPlaylistDownloading) Color(0xFFFF8297) else Color.Gray,
                                modifier = Modifier.size(18.dp))
                        }
                    }
                    LinearProgressIndicator(
                        progress = if (isThisPlaylistDownloading && offlineBatchTotal > 0) offlineBatchProcessed.toFloat() / offlineBatchTotal else downloadedCount.toFloat() / totalDownloads,
                        modifier = Modifier.fillMaxWidth().height(4.dp).clip(CircleShape),
                        color = AccentColor,
                        trackColor = Color.White.copy(alpha = 0.08f)
                    )
                    if (isThisPlaylistDownloading) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                                Text("Скачивание $offlineBatchProcessed из $offlineBatchTotal", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.labelSmall)
                                Text(offlineBatchCurrent.ifBlank { "Подготовка файлов…" }, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall, maxLines = 1)
                            }
                            TextButton(onClick = onCancelOfflineDownload, contentPadding = PaddingValues(horizontal = 8.dp, vertical = 0.dp), modifier = Modifier.height(30.dp)) {
                                Text("Стоп", color = Color(0xFFFF8B9A), style = MaterialTheme.typography.labelSmall)
                            }
                        }
                    } else {
                        Column(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(6.dp)
                        ) {
                            Button(
                                onClick = { onDownloadPlaylist(currentPlaylistId.orEmpty()) },
                                enabled = downloadedCount < totalDownloads && !offlineBatchRunning,
                                shape = RoundedCornerShape(15.dp),
                                colors = ButtonDefaults.buttonColors(
                                    containerColor = Color.White.copy(alpha = 0.035f),
                                    contentColor = Color.White,
                                    disabledContainerColor = Color.White.copy(alpha = 0.018f),
                                    disabledContentColor = Color.White.copy(alpha = 0.34f)
                                ),
                                contentPadding = PaddingValues(horizontal = 18.dp, vertical = 9.dp),
                                modifier = Modifier.fillMaxWidth().height(62.dp).drawWithContent {
                                    drawContent()
                                    drawRoundRect(
                                        color = AccentColor.copy(alpha = if (downloadedCount < totalDownloads) 0.82f else 0.30f),
                                        topLeft = Offset(1.dp.toPx(), 1.dp.toPx()),
                                        size = Size(size.width - 2.dp.toPx(), size.height - 2.dp.toPx()),
                                        cornerRadius = CornerRadius(15.dp.toPx(), 15.dp.toPx()),
                                        style = Stroke(
                                            width = 1.5.dp.toPx(),
                                            pathEffect = PathEffect.dashPathEffect(floatArrayOf(8.dp.toPx(), 5.dp.toPx()))
                                        )
                                    )
                                }
                            ) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.Center
                                ) {
                                    Icon(Icons.Default.Download, contentDescription = null, modifier = Modifier.size(21.dp))
                                    Spacer(Modifier.width(10.dp))
                                    Column(horizontalAlignment = Alignment.Start) {
                                        Text(
                                            if (downloadedCount == 0) "Скачать все" else "Докачать",
                                            style = MaterialTheme.typography.titleSmall,
                                            fontWeight = FontWeight.SemiBold
                                        )
                                        Text(
                                            "Сохранить доступные треки офлайн",
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.62f)
                                        )
                                    }
                                }
                            }
                            offlineBatchMessage?.takeIf { offlineBatchPlaylistId == currentPlaylistId }?.let {
                                Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall, maxLines = 2, textAlign = TextAlign.Center)
                            }
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(3.dp))
        if (tracks.isNotEmpty()) {
            if (selectionMode) {
                Row(Modifier.fillMaxWidth().height(38.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text("${selectedTrackIds.size} выбрано", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                    Spacer(Modifier.weight(1f))
                    TextButton(onClick = { selectedTrackIds = if (selectedTrackIds.size == visibleTracks.size) emptySet() else visibleTracks.map { it.id }.toSet() }, contentPadding = PaddingValues(horizontal = 7.dp, vertical = 0.dp)) {
                        Text(if (selectedTrackIds.size == visibleTracks.size) "Снять" else "Все", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                    }
                    if (selectedTrackIds.isNotEmpty()) {
                        TextButton(onClick = { transferMove = false; showTransferDialog = true }, contentPadding = PaddingValues(horizontal = 7.dp, vertical = 0.dp)) { Text("Копировать", color = AccentColor, style = MaterialTheme.typography.labelSmall) }
                        TextButton(onClick = { transferMove = true; showTransferDialog = true }, contentPadding = PaddingValues(horizontal = 7.dp, vertical = 0.dp)) { Text("Переместить", color = AccentColor, style = MaterialTheme.typography.labelSmall) }
                    }
                }
            }
            IosSearchField(
                value = searchQuery,
                onValueChange = { searchQuery = it },
                placeholder = "Найти трек или исполнителя",
                modifier = Modifier.fillMaxWidth().height(42.dp).padding(bottom = 2.dp)
            )
            TextButton(
                onClick = {
                    sortMode = when (sortMode) {
                        "Добавлены" -> "Название"
                        "Название" -> "Исполнитель"
                        "Исполнитель" -> "Длительность"
                        else -> "Добавлены"
                    }
                },
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 0.dp),
                modifier = Modifier.height(28.dp)
            ) {
                Text("Сортировка · $sortMode", color = AccentColor, style = MaterialTheme.typography.labelSmall)
            }
        }
        if (tracks.isEmpty()) {
            Text("В этом плейлисте пока нет треков", color = MaterialTheme.colorScheme.onSurfaceVariant)
        } else if (visibleTracks.isEmpty()) {
            Text("По запросу ничего не найдено", color = MaterialTheme.colorScheme.onSurfaceVariant)
        } else {
            LazyColumn(Modifier.weight(1f).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(3.dp), contentPadding = PaddingValues(bottom = if (miniPlayerVisible) 116.dp else 18.dp)) {
                items(visibleTracks, key = { it.id }) { track ->
                    var menuExpanded by remember(track.id) { mutableStateOf(false) }
                    val isCurrentTrack = track.id == playingTrackId
                    val rowShape = RoundedCornerShape(14.dp)
                    Box(
                        Modifier.fillMaxWidth()
                            .clip(rowShape)
                            .graphicsLayer {
                                // Clip every child layer (including the FFT bloom) to the card's rounded bounds.
                                shape = rowShape
                                clip = true
                            }
                            .background(
                                when {
                                    track.id in selectedTrackIds -> Brush.linearGradient(
                                        listOf(AccentColor.copy(alpha = 0.30f), Violet.copy(alpha = 0.22f))
                                    )
                                    isCurrentTrack -> Brush.linearGradient(
                                        listOf(Night.copy(alpha = 0.95f), Panel.copy(alpha = 0.93f), BackgroundBottom.copy(alpha = 0.91f))
                                    )
                                    else -> Brush.linearGradient(
                                        listOf(Color.White.copy(alpha = 0.075f), Color.White.copy(alpha = 0.035f))
                                    )
                                }
                            )
                            .border(
                                width = if (isCurrentTrack && isPlaying) 1.5.dp else 0.9.dp,
                                brush = when {
                                    track.id in selectedTrackIds -> Brush.linearGradient(
                                        listOf(AccentColor.copy(alpha = 0.72f), Violet.copy(alpha = 0.56f))
                                    )
                                    isCurrentTrack -> Brush.linearGradient(
                                        listOf(AccentColor.copy(alpha = if (isPlaying) 0.88f else 0.62f), Violet.copy(alpha = if (isPlaying) 0.72f else 0.48f))
                                    )
                                    else -> Brush.linearGradient(
                                        listOf(Color.White.copy(alpha = 0.16f), Color.White.copy(alpha = 0.075f))
                                    )
                                },
                                shape = rowShape
                            )
                    ) {
                        if (isCurrentTrack) {
                            Box(
                                Modifier.matchParentSize().background(
                                    Brush.linearGradient(
                                        listOf(
                                            AccentColor.copy(alpha = if (isPlaying) 0.25f else 0.12f),
                                            Violet.copy(alpha = if (isPlaying) 0.28f else 0.13f)
                                        )
                                    )
                                )
                            )
                            if (spectrumEnabled) {
                                SpectrumAnalyzerBackground(
                                    spectrumHistory,
                                    Modifier.matchParentSize(),
                                    height = 0.dp,
                                    opacity = if (isPlaying) 0.58f else 0.24f,
                                    isActive = isPlaying
                                )
                            }
                            Box(
                                Modifier.matchParentSize().background(
                                    Brush.horizontalGradient(
                                        listOf(
                                            Night.copy(alpha = 0.54f),
                                            Panel.copy(alpha = 0.14f),
                                            PanelVariant.copy(alpha = 0.34f)
                                        )
                                    )
                                )
                            )
                        }
                        Row(
                            Modifier.fillMaxWidth()
                                .hapticClickable(hapticsEnabled = hapticsEnabled) {
                                    if (selectionMode) {
                                        selectedTrackIds = if (track.id in selectedTrackIds) selectedTrackIds - track.id else selectedTrackIds + track.id
                                    } else {
                                        val playIndex = playableTracks.indexOfFirst { it.id == track.id }
                                        if (playIndex >= 0) {
                                            detailMessage = null
                                            onPlayTrack(playableTracks, playIndex)
                                        } else if (track.source == TrackSource.APPLE_MUSIC && !track.appleMusicUrl.isNullOrBlank()) {
                                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(track.appleMusicUrl)))
                                        } else if (track.source == TrackSource.SPOTIFY) {
                                            spotifyTrackWebUrl(track.spotifyId.orEmpty())?.let { url ->
                                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                                            } ?: run { detailMessage = "Ссылка Spotify для этой записи недоступна." }
                                        } else {
                                            detailMessage = "Для «${track.title}» ещё не привязан аудиофайл."
                                        }
                                    }
                                }
                                .padding(horizontal = 10.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            TrackArtwork(track.coverPath?.let { Uri.fromFile(File(it)).toString() } ?: track.coverUrl, Modifier.size(42.dp).clip(RoundedCornerShape(9.dp)))
                            Column(Modifier.weight(1f).padding(start = 9.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                                if (isCurrentTrack && isPlaying) {
                                    PlayingTrackGradientText(
                                        value = track.title,
                                        style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Bold)
                                    )
                                    PlayingTrackGradientText(
                                        value = track.artist,
                                        style = MaterialTheme.typography.bodySmall
                                    )
                                } else {
                                    Text(track.title, color = MaterialTheme.colorScheme.onBackground, fontWeight = if (isCurrentTrack) FontWeight.Bold else FontWeight.SemiBold, style = MaterialTheme.typography.bodyMedium, maxLines = 1)
                                    Text(track.artist, color = MaterialTheme.colorScheme.onBackground.copy(alpha = if (isCurrentTrack) 0.86f else 0.68f), style = MaterialTheme.typography.bodySmall, maxLines = 1)
                                }
                                if (track.source == TrackSource.APPLE_MUSIC) Text("Apple Music", color = AccentColor, style = MaterialTheme.typography.labelSmall)
                                if (track.source == TrackSource.SPOTIFY) Text("Spotify · только метаданные", color = AccentColor, style = MaterialTheme.typography.labelSmall)
                            }
                            if (selectionMode) {
                                Text(if (track.id in selectedTrackIds) "✓" else "○", color = if (track.id in selectedTrackIds) AccentColor else Color.LightGray, modifier = Modifier.padding(horizontal = 8.dp))
                            } else {
                                Box {
                                    IconButton(onClick = { menuExpanded = true }, modifier = Modifier.size(30.dp)) { Icon(Icons.Default.MoreHoriz, "Действия с треком", tint = Color.LightGray, modifier = Modifier.size(20.dp)) }
                                    DropdownMenu(expanded = menuExpanded, onDismissRequest = { menuExpanded = false }) {
                                        if (track.isPlayable) {
                                            DropdownMenuItem(text = { Text("Играть следующим") }, onClick = { onPlayNext(track); menuExpanded = false })
                                            DropdownMenuItem(text = { Text(if (track.favoriteKey in favoriteKeys) "Убрать из избранного" else "В избранное") }, onClick = { onToggleFavorite(track); menuExpanded = false })
                                        }
                                        if (sortMode == "Добавлены") {
                                            DropdownMenuItem(text = { Text("Переместить выше") }, onClick = { onReorderTrack(track, -1); menuExpanded = false })
                                            DropdownMenuItem(text = { Text("Переместить ниже") }, onClick = { onReorderTrack(track, 1); menuExpanded = false })
                                        }
                                        DropdownMenuItem(text = { Text("Изменить название и исполнителя") }, onClick = { editingTrack = track; editedTitle = track.title; editedArtist = track.artist; menuExpanded = false })
                                        if (track.source == TrackSource.SPOTIFY) {
                                            DropdownMenuItem(text = { Text("Открыть в Spotify") }, onClick = {
                                                spotifyTrackWebUrl(track.spotifyId.orEmpty())?.let { url -> context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
                                                menuExpanded = false
                                            })
                                        }
                                        if (track.source in setOf(TrackSource.VK, TrackSource.YANDEX)) {
                                            DropdownMenuItem(text = { Text(if (track.offlineDownload) "Удалить офлайн-копию" else "Скачать офлайн") }, onClick = { if (track.offlineDownload) onRemoveOffline(track) else onDownloadTrack(track); menuExpanded = false })
                                        }
                                        DropdownMenuItem(text = { Text("Удалить из плейлиста", color = Color(0xFFFF8297)) }, onClick = { onDeleteTrack(track.id); menuExpanded = false })
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        OperationStatus(detailMessage ?: importMessage, Modifier.padding(top = 4.dp))
    }
}


@Composable
private fun SettingsScreen(
    modifier: Modifier = Modifier,
    yandexConnected: Boolean,
    spotifyClientId: String,
    spotifyConnected: Boolean,
    spotifyAuthMessage: String?,
    spotifyLoginPending: Boolean,
    onSpotifyClientIdChange: (String) -> Unit,
    onSpotifySignIn: () -> Unit,
    onSpotifyDisconnect: () -> Unit,
    onImportSpotifyAccount: () -> Unit,
    yandexLoginCode: String?,
    yandexAuthMessage: String?,
    yandexLoginPending: Boolean,
    onYandexSignIn: () -> Unit,
    onYandexDisconnect: () -> Unit,
    onImportYandexAccount: () -> Unit,
    appleMusicDeveloperToken: String,
    onAppleMusicDeveloperTokenChange: (String) -> Unit,
    offlineStorageBytes: Long,
    onClearOfflineDownloads: () -> Unit,
    sleepRemainingSeconds: Long,
    sleepAfterTrack: Boolean,
    onSetSleepTimer: (Int?) -> Unit,
    onSleepAfterTrack: () -> Unit,
    eqEnabled: Boolean,
    eqGains: List<Float>,
    eqPresetName: String?,
    eqUserPresets: Map<String, UserEqPreset>,
    spectrumLibraryEnabled: Boolean,
    spectrumMiniPlayerEnabled: Boolean,
    spectrumFullPlayerEnabled: Boolean,
    hapticsEnabled: Boolean,
    keepScreenAwake: Boolean,
    showRecentTracks: Boolean,
    showWeeklyStats: Boolean,
    miniPlayerVisible: Boolean,
    coverAnimationEnabled: Boolean,
    accentColorName: String,
    appearanceThemeName: String,
    onAppearanceThemeChange: (String) -> Unit,
    onAccentColorChange: (String) -> Unit,
    onCoverAnimationChange: (Boolean) -> Unit,
    onHapticsChange: (Boolean) -> Unit,
    onKeepScreenAwakeChange: (Boolean) -> Unit,
    onShowRecentTracksChange: (Boolean) -> Unit,
    onShowWeeklyStatsChange: (Boolean) -> Unit,
    onEqEnabledChange: (Boolean) -> Unit,
    onEqGainChange: (Int, Float) -> Unit,
    spectrumHistory: List<List<Float>>,
    onApplyEqPreset: (String) -> Unit,
    onSaveEqPreset: (String) -> Unit,
    onDeleteEqPreset: (String) -> Unit,
    onResetEq: () -> Unit,
    onEqualizerVisibilityChange: (Boolean) -> Unit,
    onSpectrumLibraryToggle: (Boolean) -> Unit,
    onSpectrumMiniPlayerToggle: (Boolean) -> Unit,
    onSpectrumFullPlayerToggle: (Boolean) -> Unit
) {
    var showClearOfflineDialog by remember { mutableStateOf(false) }
    var showEqualizer by remember { mutableStateOf(false) }
    var appleTokenDraft by remember(appleMusicDeveloperToken) { mutableStateOf(appleMusicDeveloperToken) }
    var spotifyClientIdDraft by remember(spotifyClientId) { mutableStateOf(spotifyClientId) }
    val context = LocalContext.current
    val updateScope = rememberCoroutineScope()
    var updateInfo by remember { mutableStateOf<AppUpdateInfo?>(null) }
    var updateMessage by remember { mutableStateOf("Проверь наличие новых версий вручную.") }
    var updateChecking by remember { mutableStateOf(false) }
    var updateDownloading by remember { mutableStateOf(false) }
    var updateProgress by remember { mutableStateOf(0f) }
    var updateJob by remember { mutableStateOf<Job?>(null) }
    var downloadedApk by remember {
        mutableStateOf(File(context.filesDir, "updates/playlist-player-update.apk").takeIf { it.isFile && it.length() > 0L })
    }
    Column(
        modifier = modifier.fillMaxWidth()
            .fillMaxHeight()
            .clip(RoundedCornerShape(22.dp))
            .background(Brush.verticalGradient(listOf(Color.White.copy(alpha = 0.025f), Color.Transparent)))
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 1.dp)
            .padding(bottom = if (miniPlayerVisible) 116.dp else 20.dp),
        verticalArrangement = Arrangement.spacedBy(9.dp)
    ) {
        Text("Статистика прослушивания", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleMedium)
        Surface(color = Color.Transparent, shape = RoundedCornerShape(18.dp), modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(18.dp))) {
            Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Недавно прослушанное", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                        Text("Компактная лента последних треков в библиотеке", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    }
                    Switch(checked = showRecentTracks, onCheckedChange = onShowRecentTracksChange)
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Время и запуски треков", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                        Text("Сводка прослушивания за последние 7 дней", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    }
                    Switch(checked = showWeeklyStats, onCheckedChange = onShowWeeklyStatsChange)
                }
            }
        }
        Surface(color = Color.Transparent, shape = RoundedCornerShape(16.dp), modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(16.dp))) {
            Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
                Text("Стиль интерфейса", color = MaterialTheme.colorScheme.onSurface, fontWeight = FontWeight.SemiBold)
                Text("Графитовая глубина или мягкая светлая палитра", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    listOf("classic" to "Исходная", "graphite" to "Graphite Dark", "light" to "Soft Light").forEach { (name, title) ->
                        val selected = appearanceThemeName == name
                        Column(
                            Modifier.weight(1f).clip(RoundedCornerShape(12.dp))
                                .background(
                                    when (name) {
                                        "light" -> Brush.linearGradient(listOf(Color(0xFFFFF8EF), Color(0xFFE9E3EE)))
                                        "graphite" -> Brush.linearGradient(listOf(Color(0xFF17191D), Color(0xFF37313B)))
                                        else -> Brush.linearGradient(listOf(currentPalette.backgroundTop, currentPalette.backgroundBottom))
                                    }
                                )
                                .border(if (selected) 2.dp else 1.dp, if (selected) AccentColor else MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(12.dp))
                                .hapticClickable(hapticsEnabled = hapticsEnabled) { onAppearanceThemeChange(name) }
                                .padding(12.dp),
                            horizontalAlignment = Alignment.CenterHorizontally
                        ) {
                            Text(if (selected) "✓" else "Aa", color = if (name == "light") Color(0xFF302B32) else Color(0xFFF4F0F2), fontWeight = FontWeight.Bold)
                            Text(title, color = if (name == "light") Color(0xFF302B32) else Color(0xFFF4F0F2), style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
            }
        }
        Surface(color = Color.Transparent, shape = RoundedCornerShape(16.dp), modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(16.dp))) {
            Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
                Text("Цвет акцента", color = MaterialTheme.colorScheme.onSurface, fontWeight = FontWeight.SemiBold)
                Text("Цветовая палитра акцентных градиентов и элементов управления", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                Row(
                    Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.Top
                ) {
                    AccentPalettes.forEach { (name, _) ->
                        val swatchColors = accentColorsFor(name, appearanceThemeName)
                        Column(Modifier.width(58.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(5.dp)) {
                            Box(
                                Modifier.size(36.dp).clip(CircleShape)
                                    .background(Brush.linearGradient(listOf(swatchColors.first, swatchColors.second)))
                                    .hapticClickable(hapticsEnabled = hapticsEnabled) { onAccentColorChange(name) },
                                contentAlignment = Alignment.Center
                            ) {
                                if (accentColorName == name) {
                                    Box(Modifier.fillMaxSize().border(2.dp, Color.White, CircleShape), contentAlignment = Alignment.Center) {
                                        Text("✓", color = if (appearanceThemeName == "light") Color(0xFF302B32) else Color.White, fontWeight = FontWeight.Bold)
                                    }
                                }
                            }
                            Text(accentTitleFor(name, appearanceThemeName), color = MaterialTheme.colorScheme.onSurface, style = MaterialTheme.typography.labelSmall, maxLines = 1, textAlign = TextAlign.Center)
                        }
                    }
                }
            }
        }
        Surface(color = Color.Transparent, shape = RoundedCornerShape(20.dp), modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(20.dp))) {
            Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Spotify", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                Text("Подключение аккаунта и чтение личной медиатеки через Spotify Web API. Для OAuth зарегистрируй redirect URI ниже в Spotify Developer Dashboard. Приложение использует PKCE и не запрашивает пароль.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                OutlinedTextField(
                    value = spotifyClientIdDraft,
                    onValueChange = { spotifyClientIdDraft = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("Spotify Client ID") },
                    singleLine = true
                )
                Button(
                    onClick = { onSpotifyClientIdChange(spotifyClientIdDraft.trim()) },
                    enabled = spotifyClientIdDraft.trim().isNotEmpty(),
                    modifier = Modifier.fillMaxWidth()
                ) { Text("Сохранить Client ID") }
                Text("Redirect URI: ru.pohib.playlistplayer://spotify-callback", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                if (spotifyConnected) {
                    Text("Аккаунт подключён", color = Color(0xFF82DDAA), style = MaterialTheme.typography.bodySmall)
                    Button(onClick = onImportSpotifyAccount, modifier = Modifier.fillMaxWidth()) { Text("Импортировать медиатеку Spotify") }
                    Text("Импортируются личные плейлисты и сохранённые треки. Записи Spotify добавляются как метаданные и не воспроизводятся без аудиоисточника.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                    OutlinedButton(onClick = onSpotifyDisconnect, modifier = Modifier.fillMaxWidth()) { Text("Отключить Spotify") }
                } else {
                    Button(onClick = onSpotifySignIn, enabled = spotifyClientId.isNotBlank() && !spotifyLoginPending, modifier = Modifier.fillMaxWidth()) {
                        Text(if (spotifyLoginPending) "Ожидаю подтверждение…" else "Подключить Spotify")
                    }
                }
                spotifyAuthMessage?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall) }
                Text("Токены и временный PKCE verifier хранятся в зашифрованном виде через Android Keystore.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
            }
        }
        Surface(
            color = Color.Transparent,
            shape = RoundedCornerShape(16.dp),
            modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(16.dp))
        ) {
            Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        Modifier.size(42.dp).clip(RoundedCornerShape(13.dp))
                            .background(Brush.linearGradient(listOf(Color(0xFFFF4E4E), Color(0xFFFFB347)))),
                        contentAlignment = Alignment.Center
                    ) {
                        Text("Я", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleLarge)
                    }
                    Column(Modifier.weight(1f).padding(start = 12.dp)) {
                        Text("Яндекс Музыка", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                        Text(if (yandexConnected) "Аккаунт подключён" else "Аккаунт не подключён", color = if (yandexConnected) Color(0xFF75D6A0) else Color.LightGray, style = MaterialTheme.typography.bodySmall)
                    }
                    if (yandexConnected) {
                        TextButton(onClick = onYandexDisconnect) { Text("Отключить", color = Color(0xFFFF8B9A)) }
                    }
                }
                if (!yandexConnected) {
                    Button(onClick = onYandexSignIn, enabled = !yandexLoginPending, modifier = Modifier.fillMaxWidth()) {
                        Text(if (yandexLoginPending) "Ожидание подтверждения…" else "Подключить Яндекс ID")
                    }
                } else {
                    Button(onClick = onImportYandexAccount, modifier = Modifier.fillMaxWidth()) {
                        Text("Импортировать плейлисты аккаунта")
                    }
                }
                if (!yandexLoginCode.isNullOrBlank()) {
                    Surface(
                        color = Color.Transparent,
                        shape = RoundedCornerShape(14.dp),
                        modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(14.dp))
                    ) {
                        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text("Код подтверждения · скопирован", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelMedium)
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(yandexLoginCode, color = AccentColor, style = MaterialTheme.typography.headlineMedium,
                                    fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                                TextButton(onClick = {
                                    (context.getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager)
                                        .setPrimaryClip(android.content.ClipData.newPlainText("Код подтверждения Яндекс", yandexLoginCode))
                                }) { Text("Копировать", color = AccentColor) }
                            }
                            Text("Код уже находится в буфере обмена. Если браузер не открылся, перейди на страницу входа Яндекса и введи его.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
                if (!yandexAuthMessage.isNullOrBlank()) {
                    Text(yandexAuthMessage, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                }
                Text(
                    "Токен хранится в зашифрованном виде с использованием Android Keystore.",
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.labelSmall
                )
            }
        }
        Surface(color = Color.Transparent, shape = RoundedCornerShape(20.dp), modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(20.dp))) {
            Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text("Apple Music", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                Text("Импорт публичных песен и плейлистов по ссылке. Для каталога нужен Developer Token; приватный ключ Apple сюда не добавляй.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                OutlinedTextField(
                    value = appleTokenDraft,
                    onValueChange = { appleTokenDraft = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text("Apple Music Developer Token") },
                    singleLine = true
                )
                Button(
                    onClick = { onAppleMusicDeveloperTokenChange(appleTokenDraft.trim()) },
                    enabled = appleTokenDraft.trim().isNotEmpty(),
                    modifier = Modifier.fillMaxWidth()
                ) { Text("Сохранить токен") }
                OutlinedButton(
                    onClick = {},
                    enabled = false,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    Icon(Icons.Default.LibraryMusic, contentDescription = null)
                    Spacer(Modifier.width(8.dp))
                    Text("Импортировать все песни медиатеки")
                }
                Text("Импорт личной медиатеки и воспроизведение через Apple Music пока не поддерживаются в Android-версии: официальный MusicKit SDK для Android ещё не подключён.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
            }
        }
        Surface(color = Color.Transparent, shape = RoundedCornerShape(16.dp), modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(16.dp))) {
            Column(Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(7.dp)) {
                Text("Обновления приложения", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                Text(updateMessage, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                updateInfo?.let { info ->
                    if (info.isNewer) {
                        Text("Доступно: ${info.version}", color = Color(0xFF82DDAA), fontWeight = FontWeight.SemiBold)
                        Text("Размер APK · ${formatStorageSize(info.downloadSize)}", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                        if (info.releaseNotes.isNotBlank()) {
                            Text(info.releaseNotes.take(500), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall, maxLines = 5)
                        }
                        if (!info.hasPersistentReleaseSignature) {
                            Text(
                                "Этот APK не подписан постоянным release-ключом, поэтому Android не сможет безопасно обновить установленную копию. Сначала настрой ключ подписи по инструкции в docs/android-updates.md.",
                                color = Color(0xFFFFC078),
                                style = MaterialTheme.typography.bodySmall
                            )
                        } else if (updateDownloading) {
                            LinearProgressIndicator(progress = updateProgress, modifier = Modifier.fillMaxWidth(), color = AccentColor)
                            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                                Text("${(updateProgress * 100).toInt()}%", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                                Spacer(Modifier.weight(1f))
                                TextButton(onClick = { updateJob?.cancel() }) { Text("Отменить", color = Color(0xFFFF8B9A)) }
                            }
                        } else if (downloadedApk?.isFile == true) {
                            Text("APK скачан, SHA-256 и подпись проверены.", color = Color(0xFF82DDAA), style = MaterialTheme.typography.labelSmall)
                            Button(
                                onClick = {
                                    runCatching {
                                        if (!context.packageManager.canRequestPackageInstalls()) {
                                            context.startActivity(
                                                Intent(
                                                    android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                                                    Uri.parse("package:${context.packageName}")
                                                )
                                            )
                                            updateMessage = "Разреши установку приложений для Playlist Player, вернись сюда и нажми «Установить»."
                                        } else {
                                            val sessionId = startUpdateInstall(context, downloadedApk!!)
                                            updateMessage = "APK передан системному установщику (сессия $sessionId). Подтверди установку в окне Android."
                                        }
                                    }.onFailure { error ->
                                        updateMessage = error.message ?: "Не удалось запустить установщик Android."
                                    }
                                },
                                modifier = Modifier.fillMaxWidth()
                            ) { Text("Установить обновление") }
                        } else {
                            Button(
                                onClick = {
                                    if (!updateDownloading) {
                                        updateDownloading = true
                                        updateProgress = 0f
                                        updateMessage = "Скачиваю APK с GitHub…"
                                        updateJob = updateScope.launch {
                                            try {
                                                val file = withContext(Dispatchers.IO) {
                                                    downloadLatestAppRelease(context, info) { downloaded, total ->
                                                        updateProgress = (downloaded.toFloat() / total.coerceAtLeast(1L)).coerceIn(0f, 1f)
                                                    }
                                                }
                                                downloadedApk = file
                                                updateMessage = "Обновление скачано и проверено. Можно устанавливать."
                                            } catch (cancelled: kotlinx.coroutines.CancellationException) {
                                                updateMessage = "Загрузка отменена."
                                            } catch (error: Exception) {
                                                downloadedApk = null
                                                updateMessage = error.message ?: "Не удалось скачать обновление."
                                            } finally {
                                                updateDownloading = false
                                                updateJob = null
                                            }
                                        }
                                    }
                                },
                                modifier = Modifier.fillMaxWidth()
                            ) { Text("Скачать и подготовить обновление") }
                        }
                    } else {
                        Text("Установлена последняя версия (${info.currentVersion})", color = Color(0xFF82DDAA), style = MaterialTheme.typography.bodySmall)
                    }
                }
                OutlinedButton(
                    onClick = {
                        if (!updateChecking) {
                            updateChecking = true
                            updateMessage = "Проверяю GitHub Releases…"
                            updateScope.launch {
                                val result = runCatching { withContext(Dispatchers.IO) { checkLatestAppRelease(context) } }
                                result.onSuccess { info ->
                                    updateInfo = info
                                    downloadedApk = null
                                    updateMessage = when {
                                        !info.isNewer -> "Обновлений нет."
                                        !info.hasPersistentReleaseSignature -> "Новая сборка найдена, но её release-подпись ещё не настроена."
                                        else -> "Найдено обновление. Скачай APK прямо здесь."
                                    }
                                }.onFailure { error ->
                                    updateInfo = null
                                    updateMessage = error.message ?: "Не удалось проверить обновления."
                                }
                                updateChecking = false
                            }
                        }
                    },
                    enabled = !updateChecking && !updateDownloading,
                    modifier = Modifier.fillMaxWidth()
                ) {
                    if (updateChecking) {
                        CircularProgressIndicator(Modifier.size(16.dp), color = AccentColor, strokeWidth = 2.dp)
                        Spacer(Modifier.width(8.dp))
                    }
                    Text(if (updateChecking) "Проверка…" else "Проверить обновления")
                }
                Text("APK скачивается в закрытое хранилище приложения, проверяется по SHA-256, package ID и подписи. Установку завершает системный установщик Android.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
            }
        }
        Text("Офлайн-хранилище", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleMedium)
        Surface(color = Color.Transparent, shape = RoundedCornerShape(16.dp), modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(16.dp))) {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(formatStorageSize(offlineStorageBytes), color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
                Text("Занято загруженными аудиофайлами приложения", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                TextButton(onClick = { showClearOfflineDialog = true }, enabled = offlineStorageBytes > 0L) {
                    Text("Очистить офлайн-копии", color = Color(0xFFFF8B9A))
                }
            }
        }
        Text("Поведение приложения", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleMedium)
        Surface(color = Color.Transparent, shape = RoundedCornerShape(18.dp), modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(18.dp))) {
            Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Тактильный отклик плеера", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                        Text("Короткий отклик при запуске и паузе", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    }
                    Switch(checked = hapticsEnabled, onCheckedChange = onHapticsChange)
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Не выключать экран", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                        Text("Пока приложение воспроизводит музыку", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    }
                    Switch(checked = keepScreenAwake, onCheckedChange = onKeepScreenAwakeChange)
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Анимация обложки", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                        Text("Плавное 3D-вращение и лёгкая пульсация обложки во время воспроизведения", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    }
                    Switch(checked = coverAnimationEnabled, onCheckedChange = onCoverAnimationChange)
                }
            }
        }
        Text("Таймер сна", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleMedium)
        Surface(color = Color.Transparent, shape = RoundedCornerShape(18.dp), modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(18.dp))) {
            Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    when {
                        sleepRemainingSeconds > 0L -> "Остановка через ${sleepRemainingSeconds / 60}:${(sleepRemainingSeconds % 60).toString().padStart(2, '0')}"
                        sleepAfterTrack -> "Остановка после текущего трека"
                        else -> "Таймер не активен"
                    }, color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold
                )
                Text("Выбери время или остановку по завершении текущей композиции.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    listOf(15, 30, 45, 60).forEach { minutes ->
                        TextButton(onClick = { onSetSleepTimer(minutes) }, modifier = Modifier.weight(1f)) { Text("${minutes}м", color = AccentColor) }
                    }
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    TextButton(onClick = onSleepAfterTrack) { Text("После трека", color = AccentColor) }
                    TextButton(onClick = { onSetSleepTimer(null) }, enabled = sleepRemainingSeconds > 0L || sleepAfterTrack) { Text("Отключить", color = Color(0xFFFF8B9A)) }
                }
            }
        }
        Text("Звук", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleMedium)
        Surface(color = Color.Transparent, shape = RoundedCornerShape(18.dp), modifier = Modifier.fillMaxWidth().settingsGlassPanel(RoundedCornerShape(18.dp))) {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("5-полосный эквалайзер", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                        Text(eqPresetName ?: "Пользовательская настройка", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    }
                    TextButton(onClick = { showEqualizer = true; onEqualizerVisibilityChange(true) }) { Text("Настроить", color = AccentColor) }
                }
                Text("Где показывать анализатор", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("В библиотеке", color = MaterialTheme.colorScheme.onBackground)
                        Text("Подсветка строки текущего трека", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    }
                    Switch(checked = spectrumLibraryEnabled, onCheckedChange = onSpectrumLibraryToggle)
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("В мини-плеере", color = MaterialTheme.colorScheme.onBackground)
                        Text("Компактные полосы под управлением", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    }
                    Switch(checked = spectrumMiniPlayerEnabled, onCheckedChange = onSpectrumMiniPlayerToggle)
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("В полноэкранном плеере", color = MaterialTheme.colorScheme.onBackground)
                        Text("Фоновый градиентный анализатор", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodySmall)
                    }
                    Switch(checked = spectrumFullPlayerEnabled, onCheckedChange = onSpectrumFullPlayerToggle)
                }
                Text("FFT-захват работает, пока включён хотя бы один вариант. Android может запросить разрешение на анализ аудиосессии; звук не записывается.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
            }
        }
    }
    if (showEqualizer) {
        EqualizerDialog(
            enabled = eqEnabled,
            gains = eqGains,
            selectedPreset = eqPresetName,
            userPresets = eqUserPresets,
            onEnabledChange = onEqEnabledChange,
            onGainChange = onEqGainChange,
            onApplyPreset = onApplyEqPreset,
            onSavePreset = onSaveEqPreset,
            onDeletePreset = onDeleteEqPreset,
            onReset = onResetEq,
            spectrumHistory = spectrumHistory,
            onDismiss = { showEqualizer = false; onEqualizerVisibilityChange(false) }
        )
    }
    if (showClearOfflineDialog) {
        AlertDialog(
            onDismissRequest = { showClearOfflineDialog = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
            title = { Text("Очистить офлайн-копии?") },
            text = { Text("Будут удалены все скачанные аудиофайлы. Сами треки и плейлисты останутся в библиотеке.") },
            confirmButton = {
                TextButton(onClick = { showClearOfflineDialog = false; onClearOfflineDownloads() }) {
                    Text("Очистить", color = Color(0xFFFF8B9A))
                }
            },
            dismissButton = {
                TextButton(onClick = { showClearOfflineDialog = false }) { Text("Отмена") }
            }
        )
    }
}

@Composable
private fun OperationStatus(message: String?, modifier: Modifier = Modifier) {
    if (message.isNullOrBlank()) return
    val normalized = message.lowercase()
    val isWarning = listOf("предупреждение", "часть треков пропущена", "ошибок:").any { normalized.contains(it) }
    val isError = !isWarning && listOf(
        "не удалось", "ошибка", "отклон", "не предоставил", "не найден",
        "недоступ", "не разрешил", "превышает", "отсутствует коррект"
    ).any { normalized.contains(it) }
    val isRunning = listOf(
        "импортирую", "загружаю", "подготовка", "скачивается", "обновляю",
        "ожидание подтверждения", "запрашиваю код", "плеер ещё подключается"
    ).any { normalized.contains(it) }
    val tint = when {
        isError -> Color(0xFFFF7F91)
        isWarning -> Color(0xFFFFC078)
        isRunning -> AccentColor
        else -> Color(0xFF82DDAA)
    }
    val symbol = when {
        isError -> "!"
        isWarning -> "⚠"
        isRunning -> null
        else -> "✓"
    }
    Surface(
        modifier = modifier.fillMaxWidth(),
        color = tint.copy(alpha = 0.10f),
        shape = RoundedCornerShape(14.dp)
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp)
        ) {
            if (isRunning) {
                CircularProgressIndicator(
                    modifier = Modifier.size(17.dp),
                    color = tint,
                    strokeWidth = 2.dp
                )
            } else {
                Text(symbol.orEmpty(), color = tint, fontWeight = FontWeight.Bold)
            }
            Text(
                message,
                color = tint,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier.weight(1f)
            )
        }
    }
}

private fun formatStorageSize(bytes: Long): String {
    if (bytes < 1024L) return "$bytes Б"
    val units = listOf("КБ", "МБ", "ГБ")
    var value = bytes.toDouble()
    var unit = -1
    while (value >= 1024.0 && unit < units.lastIndex) {
        value /= 1024.0
        unit++
    }
    return String.format(java.util.Locale.getDefault(), "%.1f %s", value, units[unit])
}


@Composable
private fun EqualizerDialog(
    enabled: Boolean,
    gains: List<Float>,
    selectedPreset: String?,
    userPresets: Map<String, UserEqPreset>,
    onEnabledChange: (Boolean) -> Unit,
    onGainChange: (Int, Float) -> Unit,
    onApplyPreset: (String) -> Unit,
    onSavePreset: (String) -> Unit,
    onDeletePreset: (String) -> Unit,
    onReset: () -> Unit,
    spectrumHistory: List<List<Float>>,
    onDismiss: () -> Unit
) {
    val context = LocalContext.current
    val preferences = remember(context) { context.getSharedPreferences("audio-effects", android.content.Context.MODE_PRIVATE) }
    var frequencies by remember(selectedPreset) {
        mutableStateOf(
            preferences.getString("frequencies", "60,230,910,3600,14000").orEmpty()
                .split(",").mapNotNull { it.toFloatOrNull() }.take(5)
                .let { values -> if (values.size == 5) values.map { it.coerceIn(20f, 20000f) } else listOf(60f, 230f, 910f, 3600f, 14000f) }
        )
    }
    var qValues by remember(selectedPreset) {
        mutableStateOf(
            preferences.getString("q_values", "1,1,1,1,1").orEmpty()
                .split(",").mapNotNull { it.toFloatOrNull() }.take(5)
                .let { values -> if (values.size == 5) values.map { it.coerceIn(0.3f, 10f) } else List(5) { 1f } }
        )
    }
    var selectedBand by remember { mutableIntStateOf(0) }
    var showSave by remember { mutableStateOf(false) }
    var presetName by remember { mutableStateOf("") }

    fun frequencyRange(band: Int): ClosedFloatingPointRange<Float> {
        val lower = if (band == 0) 20f else frequencies[band - 1] * 1.03f
        val upper = if (band == 4) 20000f else frequencies[band + 1] / 1.03f
        return lower.coerceAtMost(upper)..upper.coerceAtLeast(lower)
    }
    fun saveCurveSettings() {
        preferences.edit().putString("frequencies", frequencies.joinToString(","))
            .putString("q_values", qValues.joinToString(",")).apply()
        ParametricEqSettings.updateCurve(frequencies, qValues)
    }
    fun updateFrequency(band: Int, value: Float) {
        val range = frequencyRange(band)
        frequencies = frequencies.toMutableList().also { it[band] = value.coerceIn(range.start, range.endInclusive) }
        saveCurveSettings()
    }
    fun responseAt(frequency: Float, onlyBand: Int? = null): Float {
        val logFrequency = kotlin.math.ln(frequency.coerceAtLeast(20f))
        var total = 0f
        for (index in 0..4) {
            if (onlyBand != null && onlyBand != index) continue
            val q = qValues[index].coerceIn(0.3f, 10f)
            val distance = logFrequency - kotlin.math.ln(frequencies[index])
            val sigma = 1f / kotlin.math.sqrt(q)
            val weight = kotlin.math.exp(-0.5f * (distance / sigma) * (distance / sigma))
            total += gains.getOrElse(index) { 0f } * weight
        }
        return total.coerceIn(-12f, 12f)
    }
    fun frequencyAtX(x: Float, width: Float): Float {
        val t = (x / width.coerceAtLeast(1f)).coerceIn(0f, 1f)
        return 20f * kotlin.math.exp(t * kotlin.math.ln(1000f))
    }
    fun gainAtY(y: Float, height: Float): Float =
        (12f - (y / height.coerceAtLeast(1f)).coerceIn(0f, 1f) * 24f).coerceIn(-12f, 12f)
    fun updateFromGraph(position: Offset, band: Int, width: Float, height: Float) {
        val range = frequencyRange(band)
        updateFrequency(band, frequencyAtX(position.x, width).coerceIn(range.start, range.endInclusive))
        onGainChange(band, gainAtY(position.y, height))
    }
    fun nearestBand(position: Offset, width: Float, height: Float): Int =
        (0..4).minByOrNull { index ->
            val x = (kotlin.math.ln(frequencies[index] / 20f) / kotlin.math.ln(1000f)) * width
            val y = ((12f - responseAt(frequencies[index])) / 24f) * height
            val dx = (position.x - x) / width.coerceAtLeast(1f)
            val dy = (position.y - y) / height.coerceAtLeast(1f)
            dx * dx + dy * dy
        } ?: 0

    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(
            color = Panel,
            shape = RoundedCornerShape(24.dp),
            modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp).border(
                1.dp,
                Brush.linearGradient(listOf(AccentColor.copy(alpha = 0.48f), Violet.copy(alpha = 0.30f), Color.White.copy(alpha = 0.10f))),
                RoundedCornerShape(24.dp)
            )
        ) {
            Column(
                Modifier.fillMaxWidth().heightIn(max = 760.dp).verticalScroll(rememberScrollState()).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(11.dp)
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("Эквалайзер", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                        Text(selectedPreset ?: "Свои настройки", color = AccentColor, style = MaterialTheme.typography.bodySmall)
                    }
                    Switch(checked = enabled, onCheckedChange = onEnabledChange)
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    listOf("НЧ", "БАС", "СЧ", "ВЧ", "ВЕРХ").forEachIndexed { index, label ->
                        val active = selectedBand == index
                        TextButton(
                            onClick = { selectedBand = index },
                            modifier = Modifier.weight(1f).clip(RoundedCornerShape(10.dp))
                                .background(if (active) AccentColor.copy(alpha = 0.20f) else Color.White.copy(alpha = 0.035f)),
                            contentPadding = PaddingValues(horizontal = 2.dp, vertical = 5.dp)
                        ) {
                            Text(label, color = if (active) AccentColor else Color.LightGray, style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.Bold)
                        }
                    }
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("Кривая АЧХ", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                    TextButton(onClick = {
                        onReset()
                        frequencies = listOf(60f, 230f, 910f, 3600f, 14000f)
                        qValues = List(5) { 1f }
                        saveCurveSettings()
                        selectedBand = 0
                    }) { Text("↺ Сбросить", color = AccentColor) }
                }
                Canvas(
                    Modifier.fillMaxWidth().height(190.dp).clip(RoundedCornerShape(14.dp))
                        .background(SurfaceDim.copy(alpha = 0.88f))
                        .pointerInput(enabled) {
                            detectDragGestures(
                                onDragStart = { point -> if (enabled) selectedBand = nearestBand(point, size.width.toFloat(), size.height.toFloat()) },
                                onDrag = { change, _ ->
                                    if (enabled) {
                                        change.consume()
                                        updateFromGraph(change.position, selectedBand, size.width.toFloat(), size.height.toFloat())
                                    }
                                }
                            )
                        }
                ) {
                    val width = size.width
                    val height = size.height
                    val xFor = { frequency: Float ->
                        (kotlin.math.ln(frequency / 20f) / kotlin.math.ln(1000f)) * width
                    }
                    val yFor = { gain: Float -> ((12f - gain.coerceIn(-12f, 12f)) / 24f) * height }
                    val liveFrame = spectrumHistory.lastOrNull()
                    if (liveFrame != null) {
                        val binCount = liveFrame.size.coerceAtLeast(1)
                        for (index in liveFrame.indices) {
                            val level = liveFrame[index].coerceIn(0f, 1f)
                            if (level <= 0.005f) continue
                            // FFT bands are logarithmic (30 Hz–16 kHz), matching the EQ graph's log frequency axis.
                            val logSpan = kotlin.math.ln(1000f)
                            val logMin = kotlin.math.ln(30f / 20f) / logSpan
                            val logMax = kotlin.math.ln(16000f / 20f) / logSpan
                            val left = width * (logMin + (logMax - logMin) * index / binCount)
                            val right = width * (logMin + (logMax - logMin) * (index + 1) / binCount)
                            val barHeight = (height * 0.72f * level).coerceAtLeast(1f)
                            drawRoundRect(
                                brush = Brush.verticalGradient(listOf(AccentColor.copy(alpha = 0.28f), Violet.copy(alpha = 0.07f))),
                                topLeft = Offset(left + 1f, height - barHeight),
                                size = Size((right - left - 2f).coerceAtLeast(1f), barHeight),
                                cornerRadius = androidx.compose.ui.geometry.CornerRadius(3.dp.toPx())
                            )
                        }
                    }
                    for (db in listOf(-12f, -6f, 0f, 6f, 12f)) {
                        val y = yFor(db)
                        drawLine(
                            color = if (db == 0f) Color.White.copy(alpha = 0.30f) else Color.White.copy(alpha = 0.09f),
                            start = Offset(0f, y), end = Offset(width, y),
                            strokeWidth = if (db == 0f) 1.2.dp.toPx() else 0.7.dp.toPx()
                        )
                    }
                    val curve = androidx.compose.ui.graphics.Path()
                    val fill = androidx.compose.ui.graphics.Path()
                    val selectedCurve = androidx.compose.ui.graphics.Path()
                    val samples = 160
                    for (sample in 0..samples) {
                        val t = sample.toFloat() / samples
                        val frequency = frequencyAtX(t * width, width)
                        val point = Offset(t * width, yFor(responseAt(frequency)))
                        val selectedPoint = Offset(t * width, yFor(responseAt(frequency, selectedBand)))
                        if (sample == 0) {
                            curve.moveTo(point.x, point.y)
                            fill.moveTo(point.x, height)
                            fill.lineTo(point.x, point.y)
                            selectedCurve.moveTo(selectedPoint.x, selectedPoint.y)
                        } else {
                            curve.lineTo(point.x, point.y)
                            fill.lineTo(point.x, point.y)
                            selectedCurve.lineTo(selectedPoint.x, selectedPoint.y)
                        }
                    }
                    fill.lineTo(width, height)
                    fill.close()
                    drawPath(fill, Brush.verticalGradient(listOf(AccentColor.copy(alpha = 0.22f), Violet.copy(alpha = 0.015f))))
                    drawPath(selectedCurve, color = Violet.copy(alpha = 0.62f), style = androidx.compose.ui.graphics.drawscope.Stroke(width = 1.4.dp.toPx()))
                    drawPath(
                        curve,
                        brush = Brush.horizontalGradient(listOf(AccentColor, Violet, AccentColor)),
                        style = androidx.compose.ui.graphics.drawscope.Stroke(width = 3.dp.toPx(), cap = androidx.compose.ui.graphics.StrokeCap.Round)
                    )
                    for (index in 0..4) {
                        val point = Offset(xFor(frequencies[index]), yFor(responseAt(frequencies[index])))
                        val active = index == selectedBand
                        if (active) drawCircle(AccentColor.copy(alpha = 0.20f), radius = 15.dp.toPx(), center = point)
                        drawCircle(if (active) Color.White else AccentColor, radius = if (active) 6.dp.toPx() else 4.dp.toPx(), center = point)
                        drawCircle(AccentColor, radius = if (active) 3.dp.toPx() else 2.dp.toPx(), center = point)
                    }
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(7.dp).clip(CircleShape).background(AccentColor))
                    Spacer(Modifier.width(6.dp))
                    Text("СПЕКТР В РЕАЛЬНОМ ВРЕМЕНИ", color = AccentColor, style = MaterialTheme.typography.labelSmall, fontWeight = FontWeight.Bold)
                    Spacer(Modifier.weight(1f))
                    Text(if (spectrumHistory.isEmpty()) "Ожидание аудио" else "LIVE", color = if (spectrumHistory.isEmpty()) Color.Gray else Color(0xFF82DDAA), style = MaterialTheme.typography.labelSmall)
                }
                Text(
                    if (spectrumHistory.isEmpty()) "Запусти воспроизведение — измеренный FFT-спектр появится поверх графика АЧХ."
                    else "Цветные полосы показывают измеренную энергию частот; линия — настройку эквалайзера.",
                    color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall
                )
                Text("Перетаскивай точки на графике: вверх/вниз — усиление, влево/вправо — частота.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                val bandGain = gains.getOrElse(selectedBand) { 0f }
                val range = frequencyRange(selectedBand)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                    Text("Полоса " + (selectedBand + 1) + " · " + String.format(java.util.Locale.getDefault(), "%.1f дБ", bandGain), color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                    Text(frequencies[selectedBand].toInt().toString() + " Гц", color = AccentColor, fontWeight = FontWeight.Bold)
                }
                Slider(value = bandGain, onValueChange = { onGainChange(selectedBand, it) }, valueRange = -12f..12f, enabled = enabled)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text("Частота", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.labelMedium)
                    Text(frequencies[selectedBand].toInt().toString() + " Гц", color = AccentColor, style = MaterialTheme.typography.labelMedium)
                }
                Slider(value = frequencies[selectedBand], onValueChange = { updateFrequency(selectedBand, it) },
                    valueRange = range.start..range.endInclusive, enabled = enabled)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text("Добротность Q", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.labelMedium)
                    Text(String.format(java.util.Locale.getDefault(), "%.2f", qValues[selectedBand]), color = AccentColor, style = MaterialTheme.typography.labelMedium)
                }
                Slider(
                    value = qValues[selectedBand],
                    onValueChange = { value ->
                        qValues = qValues.toMutableList().also { it[selectedBand] = value.coerceIn(0.3f, 10f) }
                        saveCurveSettings()
                    },
                    valueRange = 0.3f..10f, enabled = enabled
                )
                Text("Частота и Q формируют кривую АЧХ. Системный Android Equalizer может использовать фиксированные частоты полос — это зависит от устройства.", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelSmall)
                AudioEffectsController.labels.forEachIndexed { index, label ->
                    Column(verticalArrangement = Arrangement.spacedBy(1.dp)) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                            Text(label, color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.78f), style = MaterialTheme.typography.labelSmall)
                            Text(String.format(java.util.Locale.getDefault(), "%+.1f дБ", gains.getOrElse(index) { 0f }), color = AccentColor, style = MaterialTheme.typography.labelSmall)
                        }
                        Slider(value = gains.getOrElse(index) { 0f }, onValueChange = { onGainChange(index, it) }, valueRange = -12f..12f, enabled = enabled)
                    }
                }
                Text("Встроенные пресеты", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                AudioEffectsController.presets.keys.toList().chunked(2).forEach { pair ->
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        pair.forEach { name ->
                            TextButton(onClick = {
                                onApplyPreset(name)
                                val preset = userPresets[name]
                                frequencies = preset?.frequencies ?: listOf(60f, 230f, 910f, 3600f, 14000f)
                                qValues = preset?.qValues ?: List(5) { 1f }
                                saveCurveSettings()
                            }, modifier = Modifier.weight(1f)) {
                                Text(name, color = if (selectedPreset == name) AccentColor else Color.LightGray)
                            }
                        }
                        if (pair.size == 1) Spacer(Modifier.weight(1f))
                    }
                }
                if (userPresets.isNotEmpty()) {
                    Text("Мои пресеты", color = MaterialTheme.colorScheme.onBackground, fontWeight = FontWeight.SemiBold)
                    userPresets.keys.sorted().forEach { name ->
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            TextButton(onClick = {
                                onApplyPreset(name)
                                val preset = userPresets[name]
                                frequencies = preset?.frequencies ?: listOf(60f, 230f, 910f, 3600f, 14000f)
                                qValues = preset?.qValues ?: List(5) { 1f }
                                saveCurveSettings()
                            }, modifier = Modifier.weight(1f)) {
                                Text(name, color = if (selectedPreset == name) AccentColor else Color.LightGray)
                            }
                            TextButton(onClick = { onDeletePreset(name) }) { Text("Удалить", color = Color(0xFFFF8B9A)) }
                        }
                    }
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    TextButton(onClick = { showSave = true }) { Text("Сохранить пресет", color = AccentColor) }
                    TextButton(onClick = onDismiss) { Text("Готово", color = MaterialTheme.colorScheme.onBackground) }
                }
            }
        }
    }
    if (showSave) {
        AlertDialog(
            onDismissRequest = { showSave = false },
            containerColor = Panel,
            tonalElevation = 0.dp,
            title = { Text("Сохранить пресет") },
            text = { OutlinedTextField(value = presetName, onValueChange = { presetName = it.take(32) }, label = { Text("Название") }, singleLine = true) },
            confirmButton = {
                TextButton(onClick = {
                    onSavePreset(presetName)
                    presetName = ""
                    showSave = false
                }, enabled = presetName.isNotBlank()) { Text("Сохранить") }
            },
            dismissButton = { TextButton(onClick = { showSave = false }) { Text("Отмена") } }
        )
    }
}
@Composable
private fun SpectrumAnalyzerBackground(
    history: List<List<Float>>,
    modifier: Modifier = Modifier,
    height: androidx.compose.ui.unit.Dp = 104.dp,
    opacity: Float = 1f,
    isActive: Boolean = true,
    heightFraction: Float = 0.92f
) {
    // Every visible bar is driven only by the latest real Visualizer FFT frame.
    // No infinite-transition waveform is drawn when capture is silent/unavailable.
    val frame = history.lastOrNull()
    val previousFrame = history.getOrNull(history.lastIndex - 1)
    // Android Visualizer is hardware-capped (commonly around 20 capture frames/s).
    // Interpolate each captured FFT frame on Compose's vsync clock for smooth 60 Hz rendering.
    val frameProgress = remember(frame) { Animatable(0f) }
    LaunchedEffect(frame) {
        frameProgress.snapTo(0f)
        frameProgress.animateTo(
            targetValue = 1f,
            animationSpec = tween(durationMillis = 50, easing = LinearEasing)
        )
    }
    val interpolation = frameProgress.value
    Canvas(modifier.then(if (height > 0.dp) Modifier.height(height) else Modifier)) {
        if (size.width <= 0f || size.height <= 0f || frame == null) return@Canvas
        val count = AudioSpectrumCapture.BAR_COUNT
        val gap = (2.dp.toPx()).coerceAtMost(size.width / (count * 3f))
        val barWidth = ((size.width - gap * (count - 1)) / count).coerceAtLeast(1f)
        val maxHeight = size.height * heightFraction.coerceIn(0.15f, 1f)
        val alpha = opacity.coerceIn(0f, 1f) * if (isActive) 1f else 0.62f
        val colors = listOf(
            AccentColor, Violet, AccentColor, Violet
        )
        for (index in 0 until count) {
            val current = frame.getOrNull(index)?.coerceIn(0f, 1f) ?: 0f
            val previous = previousFrame?.getOrNull(index)?.coerceIn(0f, 1f) ?: current
            val measured = previous + (current - previous) * interpolation
            if (measured <= 0.001f) continue
            val x = index * (barWidth + gap)
            val barHeight = (maxHeight * measured).coerceAtLeast(1.dp.toPx())
            val top = size.height - barHeight
            val radius = (barWidth * 0.48f).coerceAtMost(4.dp.toPx())
            val barSize = Size(barWidth, barHeight)
            val topLeft = Offset(x, top)
            val gradient = Brush.verticalGradient(
                colors = colors.mapIndexed { colorIndex, color ->
                    color.copy(alpha = (0.28f + colorIndex * 0.19f) * alpha)
                },
                startY = size.height,
                endY = top
            )
            // Bloom follows measured energy too; it cannot move independently
            // and therefore cannot be mistaken for a fabricated spectrum.
            drawRoundRect(
                brush = Brush.verticalGradient(
                    listOf(colors[2].copy(alpha = 0.10f * alpha * measured), Color.Transparent)
                ),
                topLeft = Offset(x - barWidth * 0.18f, top - 3.dp.toPx()),
                size = Size(barWidth * 1.36f, barHeight + 6.dp.toPx()),
                cornerRadius = androidx.compose.ui.geometry.CornerRadius(radius * 1.4f)
            )
            drawRoundRect(
                brush = gradient,
                topLeft = topLeft,
                size = barSize,
                cornerRadius = androidx.compose.ui.geometry.CornerRadius(radius)
            )
        }
    }
}

@Composable
private fun PlayingTrackGradientText(
    value: String,
    style: androidx.compose.ui.text.TextStyle
) {
    val transition = rememberInfiniteTransition(label = "playing-track-text-gradient")
    val shift by transition.animateFloat(
        initialValue = -0.55f,
        targetValue = 1.55f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 4200, easing = LinearEasing),
            repeatMode = RepeatMode.Restart
        ),
        label = "playing-track-text-gradient-shift"
    )
    val colors = listOf(
        AccentColor, Violet, AccentColor, Violet, AccentColor
    )
    Text(
        text = value,
        maxLines = 1,
        style = style.copy(
            brush = Brush.linearGradient(
                colors = colors,
                start = Offset(shift * 120f, 0f),
                end = Offset((shift + 1.3f) * 120f, 48f)
            )
        )
    )
}

@Composable
private fun TrackArtwork(imageUri: String?, modifier: Modifier = Modifier) {
    Box(
        modifier.background(Brush.linearGradient(listOf(AccentColor, AccentColor.copy(alpha = 0.65f), PanelVariant))),
        contentAlignment = Alignment.Center
    ) {
        if (!imageUri.isNullOrBlank()) {
            AsyncImage(
                model = imageUri,
                contentDescription = "Обложка",
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize()
            )
        } else {
            Icon(
                Icons.Default.LibraryMusic,
                contentDescription = null,
                tint = Color.White.copy(alpha = 0.92f),
                modifier = Modifier.size(30.dp)
            )
        }
    }
}

@Composable
private fun AnimatedTrackArtwork(imageUri: String?, modifier: Modifier = Modifier, enabled: Boolean) {
    val transition = rememberInfiniteTransition(label = "cover-light")
    val phase by transition.animateFloat(
        0f, 1f,
        infiniteRepeatable(tween(5200, easing = LinearEasing), RepeatMode.Restart),
        label = "cover-light-phase"
    )
    val pulse by transition.animateFloat(
        1f, 1.012f,
        infiniteRepeatable(tween(2400, easing = FastOutSlowInEasing), RepeatMode.Reverse),
        label = "cover-soft-pulse"
    )
    Box(
        modifier.graphicsLayer {
            val scale = if (enabled) pulse else 1f
            scaleX = scale
            scaleY = scale
        }
    ) {
        TrackArtwork(imageUri, Modifier.fillMaxSize())
        if (enabled) {
            Canvas(Modifier.fillMaxSize()) {
                val sweep = phase * size.width * 2.2f - size.width * 0.6f
                drawRect(
                    brush = Brush.linearGradient(
                        colors = listOf(
                            Color.Transparent,
                            AccentColor.copy(alpha = 0.18f),
                            Color.White.copy(alpha = 0.10f),
                            Violet.copy(alpha = 0.16f),
                            Color.Transparent
                        ),
                        start = Offset(sweep, 0f),
                        end = Offset(sweep + size.width * 0.9f, size.height)
                    )
                )
                drawRoundRect(
                    brush = Brush.linearGradient(listOf(AccentColor.copy(alpha = 0.72f), Violet.copy(alpha = 0.48f))),
                    style = androidx.compose.ui.graphics.drawscope.Stroke(width = 1.2.dp.toPx()),
                    cornerRadius = androidx.compose.ui.geometry.CornerRadius(12.dp.toPx())
                )
            }
        }
    }
}

@Composable
private fun MiniPlayer(
    title: String,
    artist: String,
    artworkUri: String?,
    playing: Boolean,
    coverAnimationEnabled: Boolean,
    positionMs: Long,
    durationMs: Long,
    onToggle: () -> Unit,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
    hapticsEnabled: Boolean,
    spectrumEnabled: Boolean,
    spectrumHistory: List<List<Float>>,
    hazeState: HazeState,
    modifier: Modifier = Modifier,
    onExpand: () -> Unit
) {
    val coverScale by animateFloatAsState(
        targetValue = if (playing) 1f else 0.97f,
        animationSpec = tween(durationMillis = if (coverAnimationEnabled) 420 else 0),
        label = "mini-cover-scale"
    )
    val progress = if (durationMs > 0L) (positionMs.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f) else 0f
    val miniShape = RoundedCornerShape(20.dp)
    Surface(
        color = Color.Transparent,
        shape = miniShape,
        shadowElevation = 15.dp,
        modifier = modifier
            .hazeChild(
                state = hazeState,
                style = HazeStyle(
                    backgroundColor = Panel,
                    tint = HazeTint(Panel.copy(alpha = 0.40f)),
                    blurRadius = 22.dp,
                    noiseFactor = 0.12f
                )
            )
            .clip(miniShape)
            .hapticClickable(hapticsEnabled = hapticsEnabled, onClick = onExpand)
    ) {
        Column(
            Modifier
                .clip(miniShape)
                .background(
                    Brush.linearGradient(
                        listOf(
                            Panel,
                            PanelVariant,
                            PanelVariant,
                            AccentColor.copy(alpha = 0.30f)
                        )
                    )
                )
                .border(
                    width = 1.dp,
                    brush = Brush.linearGradient(
                        listOf(
                            AccentColor.copy(alpha = if (playing) 0.52f else 0.30f),
                            Color.White.copy(alpha = 0.20f),
                            Violet.copy(alpha = if (playing) 0.42f else 0.24f)
                        )
                    ),
                    shape = miniShape
                )
        ) {
            Row(
                Modifier.fillMaxWidth().padding(horizontal = 11.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                AnimatedTrackArtwork(
                    artworkUri,
                    Modifier.size(44.dp).clip(RoundedCornerShape(10.dp)).graphicsLayer {
                        scaleX = coverScale
                        scaleY = coverScale
                    },
                    enabled = coverAnimationEnabled && playing
                )
                Column(Modifier.weight(1f).padding(start = 8.dp, end = 3.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                    Text(title, color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.SemiBold, maxLines = 1)
                    Text(artist.ifBlank { "Локальная библиотека" }, color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.62f), style = MaterialTheme.typography.bodySmall, maxLines = 1)
                }
                HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onPrevious, modifier = Modifier.size(34.dp)) {
                    Icon(Icons.Default.SkipPrevious, "Предыдущий трек", tint = MaterialTheme.colorScheme.onSurface, modifier = Modifier.size(23.dp))
                }
                HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onToggle, modifier = Modifier.size(36.dp)) {
                    Box(
                        Modifier.size(32.dp).clip(CircleShape)
                            .background(Brush.linearGradient(listOf(AccentColor, Violet))),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(if (playing) Icons.Default.Pause else Icons.Default.PlayArrow, "Воспроизвести или поставить на паузу", tint = Color.White, modifier = Modifier.size(20.dp))
                    }
                }
                HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onNext, modifier = Modifier.size(34.dp)) {
                    Icon(Icons.Default.SkipNext, "Следующий трек", tint = MaterialTheme.colorScheme.onSurface, modifier = Modifier.size(23.dp))
                }
            }
            if (spectrumEnabled) {
                SpectrumAnalyzerBackground(
                    history = spectrumHistory,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp)
                        .clip(RoundedCornerShape(8.dp)),
                    height = 22.dp,
                    opacity = if (playing) 0.78f else 0.32f,
                    isActive = playing
                )
            }
            Box(Modifier.fillMaxWidth().padding(horizontal = 12.dp).height(3.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.11f))) {
                Box(Modifier.fillMaxWidth(progress).height(3.dp).background(Brush.horizontalGradient(listOf(AccentColor, Violet))))
            }
        }
    }
}

@Composable
private fun FullPlayerDialog(
    playlists: List<PlaylistEntity>,
    currentTrack: TrackEntity?,
    favoriteKeys: Set<String>,
    onDeleteTrack: (String) -> Unit,
    onRemoveOffline: (TrackEntity) -> Unit,
    onTransferTracks: (List<TrackEntity>, String, Boolean) -> Unit,
    onToggleFavorite: (TrackEntity) -> Unit,
    onEditTrack: (TrackEntity, String, String) -> Unit,
    onLinkVkAudio: (TrackEntity, String) -> Unit,
    onPickTrackAudio: (TrackEntity) -> Unit,
    onUnlinkLocalAudio: (TrackEntity) -> Unit,
    onPlayNext: (TrackEntity) -> Unit,
    title: String,
    artist: String,
    artworkUri: String?,
    sleepRemainingSeconds: Long,
    sleepAfterTrack: Boolean,
    onSetSleepTimer: (Int?) -> Unit,
    onSleepAfterTrack: () -> Unit,
    playing: Boolean,
    coverAnimationEnabled: Boolean,
    shuffle: Boolean,
    repeat: Boolean,
    positionMs: Long,
    durationMs: Long,
    playbackSpeed: Float,
    volume: Float,
    onVolumeChange: (Float) -> Unit,
    queueTracks: List<TrackEntity>,
    queueIndex: Int,
    onSelectQueueItem: (Int) -> Unit,
    onRemoveQueueItem: (Int) -> Unit,
    onMoveQueueItem: (Int, Int) -> Unit,
    onClearUpcomingQueue: () -> Unit,
    onDismiss: () -> Unit,
    onToggle: () -> Unit,
    onPrevious: () -> Unit,
    onNext: () -> Unit,
    onShuffle: () -> Unit,
    onRepeat: () -> Unit,
    onSeek: (Long) -> Unit,
    onSpeedChange: () -> Unit,
    spectrumEnabled: Boolean,
    spectrumHistory: List<List<Float>>,
    hapticsEnabled: Boolean
) {
    val context = LocalContext.current
    var showQueue by remember { mutableStateOf(false) }
    var showSleepTimer by remember { mutableStateOf(false) }
    var showTrackMenu by remember { mutableStateOf(false) }
    var coverDragOffset by remember { mutableStateOf(0f) }
    var seekPreviewMs by remember(queueIndex) { mutableStateOf<Long?>(null) }
    val coverTranslation by animateFloatAsState(coverDragOffset, animationSpec = tween(110), label = "cover-swipe-offset")
    var showTransferDialog by remember { mutableStateOf(false) }
    var transferMovesTrack by remember { mutableStateOf(false) }
    var editingCurrentTrack by remember { mutableStateOf(false) }
    var showVkLinkDialog by remember { mutableStateOf(false) }
    var vkAudioLink by remember { mutableStateOf("") }
    var editedCurrentTitle by remember { mutableStateOf("") }
    var editedCurrentArtist by remember { mutableStateOf("") }
    val coverScale by animateFloatAsState(
        targetValue = if (playing) 1f else 0.96f,
        animationSpec = tween(durationMillis = if (coverAnimationEnabled) 350 else 0),
        label = "full-cover-scale"
    )
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Surface(
            modifier = Modifier.fillMaxSize(),
            color = Night,
            shape = RoundedCornerShape(0.dp)
        ) {
            Box(Modifier.fillMaxSize().background(
                Brush.verticalGradient(
                    colorStops = arrayOf(
                        0.0f to Night,
                        0.38f to PanelVariant,
                        0.72f to PanelVariant,
                        1.0f to BackgroundBottom
                    )
                )
            )) {
                if (!artworkUri.isNullOrBlank()) {
                    AsyncImage(
                        model = artworkUri,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize().blur(76.dp).graphicsLayer {
                            scaleX = 1.35f
                            scaleY = 1.35f
                            alpha = 0.30f
                        }
                    )
                    Box(Modifier.fillMaxSize().background(Brush.verticalGradient(
                        listOf(Night.copy(alpha = 0.79f), Panel.copy(alpha = 0.72f), BackgroundBottom.copy(alpha = 0.82f))
                    )))
                }
                if (spectrumEnabled) {
                    SpectrumAnalyzerBackground(
                        history = spectrumHistory,
                        modifier = Modifier.fillMaxWidth().fillMaxHeight(0.58f)
                            .align(Alignment.BottomCenter),
                        height = 0.dp,
                        opacity = if (playing) 0.34f else 0.10f,
                        isActive = playing,
                        heightFraction = 0.80f
                    )
                }
                Column(
                    Modifier.fillMaxSize().padding(horizontal = 20.dp, vertical = 14.dp).verticalScroll(rememberScrollState()),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(14.dp)
                ) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onDismiss) { Icon(Icons.Default.Close, "Закрыть", tint = Color.White) }
                    Text("СЕЙЧАС ИГРАЕТ", color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelMedium,
                        modifier = Modifier.weight(1f))
                    Box {
                        HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = { showTrackMenu = true }, enabled = currentTrack != null) {
                            Icon(Icons.Default.MoreHoriz, "Настройки трека", tint = Color.LightGray)
                        }
                        DropdownMenu(expanded = showTrackMenu, onDismissRequest = { showTrackMenu = false }) {
                            if (currentTrack != null) {
                                DropdownMenuItem(
                                    text = { Text("Играть следующим") },
                                    onClick = { onPlayNext(currentTrack); showTrackMenu = false }
                                )
                                DropdownMenuItem(
                                    text = { Text(if (currentTrack.favoriteKey in favoriteKeys) "Убрать из избранного" else "В избранное", color = MaterialTheme.colorScheme.onBackground) },
                                    onClick = { onToggleFavorite(currentTrack); showTrackMenu = false }
                                )
                                DropdownMenuItem(
                                    text = { Text("Изменить название и исполнителя") },
                                    onClick = {
                                        editedCurrentTitle = currentTrack.title
                                        editedCurrentArtist = currentTrack.artist
                                        editingCurrentTrack = true
                                        showTrackMenu = false
                                    }
                                )
                                if (currentTrack.source != TrackSource.APPLE_MUSIC) {
                                    DropdownMenuItem(
                                        text = { Text("Привязать аудио VK") },
                                        onClick = {
                                            vkAudioLink = ""
                                            showVkLinkDialog = true
                                            showTrackMenu = false
                                        }
                                    )
                                    DropdownMenuItem(
                                        text = { Text("Выбрать локальный аудиофайл") },
                                        onClick = {
                                            onPickTrackAudio(currentTrack)
                                            showTrackMenu = false
                                        }
                                    )
                                    if (currentTrack.source != TrackSource.LOCAL &&
                                        !currentTrack.localUri.isNullOrBlank() && !currentTrack.offlineDownload
                                    ) {
                                        DropdownMenuItem(
                                            text = { Text("Отвязать локальный файл", color = Color(0xFFFFB36B)) },
                                            onClick = {
                                                onUnlinkLocalAudio(currentTrack)
                                                showTrackMenu = false
                                            }
                                        )
                                    }
                                }
                                if (playlists.any { it.id == currentTrack.playlistId }) {
                                    DropdownMenuItem(
                                        text = { Text("Переместить в плейлист") },
                                        onClick = {
                                            transferMovesTrack = true
                                            showTrackMenu = false
                                            showTransferDialog = true
                                        }
                                    )
                                    DropdownMenuItem(
                                        text = { Text("Скопировать в плейлист") },
                                        onClick = {
                                            transferMovesTrack = false
                                            showTrackMenu = false
                                            showTransferDialog = true
                                        }
                                    )
                                    DropdownMenuItem(
                                        text = { Text("Удалить из плейлиста", color = Color(0xFFFF7777)) },
                                        onClick = {
                                            onDeleteTrack(currentTrack.id)
                                            showTrackMenu = false
                                        }
                                    )
                                }
                                currentTrack.yandexUrl?.takeIf { it.isNotBlank() }?.let { url ->
                                    DropdownMenuItem(
                                        text = { Text("Открыть в Яндекс Музыке") },
                                        onClick = {
                                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                                            showTrackMenu = false
                                        }
                                    )
                                }
                                currentTrack.appleMusicUrl?.takeIf { it.isNotBlank() }?.let { url ->
                                    DropdownMenuItem(
                                        text = { Text("Открыть в Apple Music") },
                                        onClick = {
                                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                                            showTrackMenu = false
                                        }
                                    )
                                }
                                if (currentTrack.offlineDownload) {
                                    DropdownMenuItem(
                                        text = { Text("Удалить скачанный файл", color = Color(0xFFFF7777)) },
                                        onClick = {
                                            onRemoveOffline(currentTrack)
                                            showTrackMenu = false
                                        }
                                    )
                                }
                            }
                        }
                    }
                }
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    Box(
                        Modifier.fillMaxWidth(0.82f).widthIn(max = 340.dp).aspectRatio(1f)
                            .graphicsLayer { translationX = coverTranslation }
                            .clip(RoundedCornerShape(28.dp))
                            .background(Brush.linearGradient(listOf(Color.White.copy(alpha = 0.12f), Color.White.copy(alpha = 0.025f))))
                            .border(1.dp, Brush.linearGradient(listOf(AccentColor.copy(alpha = 0.46f), Violet.copy(alpha = 0.40f))), RoundedCornerShape(30.dp))
                            .pointerInput(queueIndex) {
                                detectHorizontalDragGestures(
                                    onHorizontalDrag = { change, dragAmount ->
                                        change.consume()
                                        coverDragOffset = (coverDragOffset + dragAmount).coerceIn(-150f, 150f)
                                    },
                                    onDragEnd = {
                                        if (coverDragOffset < -64f) onNext()
                                        else if (coverDragOffset > 64f) onPrevious()
                                        coverDragOffset = 0f
                                    }
                                )
                            },
                        contentAlignment = Alignment.Center
                    ) {
                        AnimatedTrackArtwork(
                            artworkUri,
                            Modifier.fillMaxSize().padding(9.dp).clip(RoundedCornerShape(22.dp)).graphicsLayer {
                                scaleX = coverScale
                                scaleY = coverScale
                            },
                            enabled = coverAnimationEnabled && playing
                        )
                    }
                    Row(Modifier.fillMaxWidth().padding(horizontal = 2.dp), horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically) {
                        HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onPrevious, modifier = Modifier.size(44.dp)) {
                            Icon(Icons.Default.SkipPrevious, "Предыдущий трек", tint = Color.White.copy(alpha = 0.48f), modifier = Modifier.size(25.dp))
                        }
                        HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onNext, modifier = Modifier.size(44.dp)) {
                            Icon(Icons.Default.SkipNext, "Следующий трек", tint = Color.White.copy(alpha = 0.48f), modifier = Modifier.size(25.dp))
                        }
                    }
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(title.ifBlank { " " }, color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleLarge,
                            fontWeight = FontWeight.Bold, maxLines = 2)
                        Text(artist.ifBlank { "Локальная библиотека" }, color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.66f),
                            style = MaterialTheme.typography.bodyMedium, maxLines = 1)
                    }
                    if (currentTrack != null) {
                        HapticIconButton(
                            hapticsEnabled = hapticsEnabled,
                            onClick = { onToggleFavorite(currentTrack) },
                            modifier = Modifier.size(44.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.075f))
                        ) {
                            Icon(
                                if (currentTrack.favoriteKey in favoriteKeys) Icons.Default.Favorite else Icons.Default.FavoriteBorder,
                                "В избранное", tint = if (currentTrack.favoriteKey in favoriteKeys) AccentColor else Color.White,
                                modifier = Modifier.size(22.dp)
                            )
                        }
                    }
                }
                Surface(
                    color = Color.White.copy(alpha = 0.055f),
                    shape = RoundedCornerShape(22.dp),
                    modifier = Modifier.fillMaxWidth().border(
                        1.dp,
                        Brush.linearGradient(listOf(AccentColor.copy(alpha = 0.28f), Violet.copy(alpha = 0.22f), Color.White.copy(alpha = 0.07f))),
                        RoundedCornerShape(22.dp)
                    )
                ) {
                    Column(Modifier.padding(horizontal = 16.dp, vertical = 14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Canvas(
                            Modifier.fillMaxWidth().height(28.dp)
                                .pointerInput(durationMs) {
                                    detectTapGestures { offset ->
                                        if (durationMs > 0L && size.width > 0) {
                                            onSeek((offset.x / size.width).coerceIn(0f, 1f).times(durationMs).toLong())
                                        }
                                    }
                                }
                                .pointerInput(durationMs) {
                                    detectHorizontalDragGestures(
                                        onHorizontalDrag = { change, _ ->
                                            change.consume()
                                            if (durationMs > 0L && size.width > 0) {
                                                seekPreviewMs = (change.position.x / size.width).coerceIn(0f, 1f).times(durationMs).toLong()
                                            }
                                        },
                                        onDragEnd = {
                                            seekPreviewMs?.let(onSeek)
                                            seekPreviewMs = null
                                        },
                                        onDragCancel = { seekPreviewMs = null }
                                    )
                                }
                        ) {
                            val displayedPosition = seekPreviewMs ?: positionMs
                            val progress = if (durationMs > 0L) (displayedPosition.toFloat() / durationMs.toFloat()).coerceIn(0f, 1f) else 0f
                            val trackHeight = 7.dp.toPx()
                            val knobX = (size.width * progress).coerceIn(9.5.dp.toPx(), (size.width - 9.5.dp.toPx()).coerceAtLeast(9.5.dp.toPx()))
                            drawRoundRect(Color.White.copy(alpha = 0.13f), topLeft = Offset(0f, center.y - trackHeight / 2f),
                                size = Size(size.width, trackHeight), cornerRadius = androidx.compose.ui.geometry.CornerRadius(trackHeight / 2f))
                            drawRoundRect(Brush.horizontalGradient(listOf(AccentColor, Violet)), topLeft = Offset(0f, center.y - trackHeight / 2f),
                                size = Size(size.width * progress, trackHeight), cornerRadius = androidx.compose.ui.geometry.CornerRadius(trackHeight / 2f))
                            drawCircle(AccentColor.copy(alpha = 0.28f), radius = 14.dp.toPx(), center = Offset(knobX, center.y))
                            drawCircle(Color.White, radius = 9.5.dp.toPx(), center = Offset(knobX, center.y))
                        }
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                            Text(formatTime(positionMs), color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.62f), style = MaterialTheme.typography.labelSmall)
                            Text(formatTime(durationMs), color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.62f), style = MaterialTheme.typography.labelSmall)
                        }
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                            HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onShuffle, modifier = Modifier.size(42.dp)) {
                                Icon(Icons.Default.Shuffle, "Перемешивание", tint = if (shuffle) AccentColor else Color.White.copy(alpha = 0.58f), modifier = Modifier.size(21.dp))
                            }
                            HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onPrevious, modifier = Modifier.size(46.dp)) {
                                Icon(Icons.Default.SkipPrevious, "Предыдущий трек", tint = Color.White, modifier = Modifier.size(29.dp))
                            }
                            HapticIconButton(
                                hapticsEnabled = hapticsEnabled, onClick = onToggle,
                                modifier = Modifier.size(68.dp).clip(CircleShape)
                                    .background(Brush.linearGradient(listOf(AccentColor, Violet, Violet.copy(alpha = 0.88f))))
                                    .border(1.dp, Color.White.copy(alpha = 0.34f), CircleShape)
                            ) { Icon(if (playing) Icons.Default.Pause else Icons.Default.PlayArrow, "Воспроизвести или пауза", tint = Color.White, modifier = Modifier.size(31.dp)) }
                            HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onNext, modifier = Modifier.size(46.dp)) {
                                Icon(Icons.Default.SkipNext, "Следующий трек", tint = Color.White, modifier = Modifier.size(29.dp))
                            }
                            HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onRepeat, modifier = Modifier.size(42.dp)) {
                                Icon(Icons.Default.Repeat, "Повтор", tint = if (repeat) AccentColor else Color.White.copy(alpha = 0.58f), modifier = Modifier.size(21.dp))
                            }
                        }
                    }
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Icon(if (volume > 0f) Icons.Default.VolumeUp else Icons.Default.VolumeOff, "Громкость", tint = Color.White.copy(alpha = 0.72f))
                    Slider(value = volume, onValueChange = onVolumeChange, valueRange = 0f..1f, steps = 999, modifier = Modifier.weight(1f))
                    Text("${(volume * 100f).toInt()}%", color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.72f), style = MaterialTheme.typography.labelSmall, modifier = Modifier.width(38.dp))
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceEvenly, verticalAlignment = Alignment.CenterVertically) {
                    HapticTextButton(onClick = { showQueue = true }, hapticsEnabled = hapticsEnabled) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Icon(Icons.Default.QueueMusic, null, tint = Color.White.copy(alpha = 0.86f), modifier = Modifier.size(17.dp))
                            Text("Очередь", color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.86f))
                        }
                    }
                    HapticTextButton(onClick = { showSleepTimer = true }, hapticsEnabled = hapticsEnabled) {
                        Text("Таймер", color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.86f))
                    }
                    HapticTextButton(onClick = onSpeedChange, hapticsEnabled = hapticsEnabled) {
                        Text("${playbackSpeed.toString().removeSuffix(".0")}×", color = AccentColor, fontWeight = FontWeight.Bold)
                    }
                }
                if (sleepRemainingSeconds > 0L || sleepAfterTrack) {
                    Text(
                        if (sleepAfterTrack) "Остановится после текущего трека" else "Таймер сна · ${formatTime(sleepRemainingSeconds * 1000L)}",
                        color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.55f), style = MaterialTheme.typography.labelSmall
                    )
                }

            }
            }
        }
        if (showSleepTimer) {
            AlertDialog(
                onDismissRequest = { showSleepTimer = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
                title = { Text("Таймер сна", color = MaterialTheme.colorScheme.onBackground) },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            when {
                                sleepRemainingSeconds > 0L -> "Остановка через ${formatTime(sleepRemainingSeconds * 1000L)}"
                                sleepAfterTrack -> "Остановка после текущего трека"
                                else -> "Выбери, когда остановить воспроизведение"
                            }, color = MaterialTheme.colorScheme.onSurfaceVariant
                        )
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                            listOf(15, 30, 45, 60).forEach { minutes ->
                                TextButton(onClick = { onSetSleepTimer(minutes); showSleepTimer = false }, modifier = Modifier.weight(1f)) {
                                    Text("${minutes}м", color = AccentColor)
                                }
                            }
                        }
                        TextButton(onClick = { onSleepAfterTrack(); showSleepTimer = false }) {
                            Text("После текущего трека", color = AccentColor)
                        }
                        TextButton(onClick = { onSetSleepTimer(null); showSleepTimer = false },
                            enabled = sleepRemainingSeconds > 0L || sleepAfterTrack) {
                            Text("Отключить таймер", color = Color(0xFFFF8B9A))
                        }
                    }
                },
                confirmButton = { TextButton(onClick = { showSleepTimer = false }) { Text("Готово") } }
            )
        }
        if (showVkLinkDialog && currentTrack != null) {
            AlertDialog(
                onDismissRequest = { showVkLinkDialog = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
                title = { Text("Привязать аудио VK") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(
                            "Вставь ссылку на отдельную аудиозапись VK. Метаданные текущего трека сохранятся.",
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            style = MaterialTheme.typography.bodySmall
                        )
                        OutlinedTextField(
                            value = vkAudioLink,
                            onValueChange = { vkAudioLink = it },
                            label = { Text("Ссылка VK") },
                            placeholder = { Text("https://vk.ru/audio-123_456_...") },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth()
                        )
                    }
                },
                confirmButton = {
                    TextButton(
                        onClick = {
                            onLinkVkAudio(currentTrack, vkAudioLink.trim())
                            showVkLinkDialog = false
                        },
                        enabled = vkAudioLink.isNotBlank()
                    ) { Text("Привязать") }
                },
                dismissButton = {
                    TextButton(onClick = { showVkLinkDialog = false }) { Text("Отмена") }
                }
            )
        }
        if (editingCurrentTrack && currentTrack != null) {
            AlertDialog(
                onDismissRequest = { editingCurrentTrack = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
                title = { Text("Изменить информацию о треке") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        OutlinedTextField(
                            value = editedCurrentTitle,
                            onValueChange = { editedCurrentTitle = it },
                            label = { Text("Название") },
                            singleLine = true
                        )
                        OutlinedTextField(
                            value = editedCurrentArtist,
                            onValueChange = { editedCurrentArtist = it },
                            label = { Text("Исполнитель") },
                            singleLine = true
                        )
                    }
                },
                confirmButton = {
                    TextButton(
                        onClick = {
                            onEditTrack(currentTrack, editedCurrentTitle, editedCurrentArtist)
                            editingCurrentTrack = false
                        },
                        enabled = editedCurrentTitle.isNotBlank() && editedCurrentArtist.isNotBlank()
                    ) { Text("Сохранить") }
                },
                dismissButton = {
                    TextButton(onClick = { editingCurrentTrack = false }) { Text("Отмена") }
                }
            )
        }
        if (showTransferDialog) {
            AlertDialog(
                onDismissRequest = { showTransferDialog = false },
                containerColor = Panel,
                tonalElevation = 0.dp,
                title = { Text(if (transferMovesTrack) "Переместить трек" else "Скопировать трек") },
                text = {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        val destinations = playlists.filter { it.id != currentTrack?.playlistId }
                        if (destinations.isEmpty()) {
                            Text("Нет других плейлистов", color = MaterialTheme.colorScheme.onSurfaceVariant)
                        } else {
                            destinations.forEach { playlist ->
                                TextButton(
                                    onClick = {
                                        currentTrack?.let { onTransferTracks(listOf(it), playlist.id, transferMovesTrack) }
                                        showTransferDialog = false
                                    },
                                    modifier = Modifier.fillMaxWidth()
                                ) {
                                    Text(playlist.title, color = MaterialTheme.colorScheme.onBackground, textAlign = TextAlign.Start,
                                        modifier = Modifier.fillMaxWidth())
                                }
                            }
                        }
                    }
                },
                confirmButton = { TextButton(onClick = { showTransferDialog = false }) { Text("Закрыть") } }
            )
        }
        if (showQueue) {
            QueueDialog(
                tracks = queueTracks,
                currentIndex = queueIndex,
                onDismiss = { showQueue = false },
                onSelect = { index ->
                    onSelectQueueItem(index)
                    showQueue = false
                },
                onRemove = onRemoveQueueItem,
                onMove = onMoveQueueItem,
                onClearUpcoming = onClearUpcomingQueue,
                hapticsEnabled = hapticsEnabled
            )
        }
    }
}

@Composable
private fun QueueDialog(
    tracks: List<TrackEntity>,
    currentIndex: Int,
    onDismiss: () -> Unit,
    onSelect: (Int) -> Unit,
    onRemove: (Int) -> Unit,
    onMove: (Int, Int) -> Unit,
    onClearUpcoming: () -> Unit,
    hapticsEnabled: Boolean
) {
    val listState = rememberLazyListState()
    LaunchedEffect(Unit) {
        if (currentIndex in tracks.indices) {
            listState.scrollToItem(currentIndex)
            val layout = listState.layoutInfo
            val currentItem = layout.visibleItemsInfo.firstOrNull { it.index == currentIndex }
            if (currentItem != null) {
                val centeredOffset = queueCenterScrollOffset(layout.viewportSize.height, currentItem.size)
                listState.scrollToItem(currentIndex, centeredOffset)
            }
        }
    }
    val dragScope = rememberCoroutineScope()
    var draggedIndex by remember { mutableIntStateOf(-1) }
    var dragOffset by remember { mutableStateOf(0f) }
    var autoScrollDirection by remember { mutableIntStateOf(0) }
    var autoScrollJob by remember { mutableStateOf<Job?>(null) }

    fun stopAutoScroll() {
        autoScrollJob?.cancel()
        autoScrollJob = null
        autoScrollDirection = 0
    }

    fun updateAutoScroll(center: Float) {
        val layout = listState.layoutInfo
        val direction = queueAutoScrollDirection(
            draggedCenter = center,
            viewportStart = layout.viewportStartOffset.toFloat(),
            viewportEnd = layout.viewportEndOffset.toFloat(),
            edgeSize = 58f
        )
        if (direction == autoScrollDirection) return
        stopAutoScroll()
        if (direction != 0 && draggedIndex >= 0) {
            autoScrollDirection = direction
            autoScrollJob = dragScope.launch {
                while (draggedIndex >= 0 && autoScrollDirection == direction) {
                    listState.scrollBy(direction * 18f)
                    delay(16)
                }
            }
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false)
    ) {
        Surface(
            color = Panel,
            shape = RoundedCornerShape(28.dp),
            modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp)
                .heightIn(max = 680.dp)
                .border(
                    1.dp,
                    Brush.linearGradient(
                        listOf(AccentColor.copy(alpha = 0.48f), Violet.copy(alpha = 0.32f), Color.White.copy(alpha = 0.09f))
                    ),
                    RoundedCornerShape(28.dp)
                )
        ) {
            Column(
                Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        Modifier.size(44.dp).clip(RoundedCornerShape(15.dp))
                            .background(Brush.linearGradient(listOf(AccentColor.copy(alpha = 0.30f), Violet.copy(alpha = 0.20f))))
                            .border(1.dp, Color.White.copy(alpha = 0.10f), RoundedCornerShape(15.dp)),
                        contentAlignment = Alignment.Center
                    ) {
                        Icon(Icons.Default.QueueMusic, null, tint = Color.White, modifier = Modifier.size(23.dp))
                    }
                    Column(
                        Modifier.weight(1f).padding(start = 12.dp),
                        verticalArrangement = Arrangement.spacedBy(2.dp)
                    ) {
                        Text("Очередь", color = MaterialTheme.colorScheme.onBackground, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
                        Text(
                            if (tracks.isEmpty()) "Нет треков" else
                                "${tracks.size} композиций · ${if (currentIndex in tracks.indices) "трек ${currentIndex + 1} из ${tracks.size}" else "ожидают воспроизведения"}",
                            color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.56f),
                            style = MaterialTheme.typography.labelSmall,
                            maxLines = 1
                        )
                    }
                    HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = onDismiss, modifier = Modifier.size(40.dp)) {
                        Icon(Icons.Default.Close, "Закрыть очередь", tint = Color.White.copy(alpha = 0.72f))
                    }
                }
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("СЛЕДУЮТ ДАЛЕЕ", color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.42f), style = MaterialTheme.typography.labelSmall,
                        letterSpacing = 1.1.sp, modifier = Modifier.weight(1f))
                    if (currentIndex in tracks.indices && currentIndex < tracks.lastIndex) {
                        TextButton(onClick = onClearUpcoming, contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp)) {
                            Text("Очистить", color = Color(0xFFFF9AAA), style = MaterialTheme.typography.labelMedium)
                        }
                    }
                }
                if (tracks.isEmpty()) {
                    Box(Modifier.fillMaxWidth().height(150.dp), contentAlignment = Alignment.Center) {
                        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Icon(Icons.Default.QueueMusic, null, tint = Color.White.copy(alpha = 0.28f), modifier = Modifier.size(34.dp))
                            Text("Очередь пока пуста", color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.62f))
                        }
                    }
                } else {
                    LazyColumn(
                        state = listState,
                        modifier = Modifier.heightIn(max = 540.dp).fillMaxWidth(),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                        contentPadding = PaddingValues(bottom = 4.dp)
                    ) {
                        items(tracks.indices.toList(), key = { index -> "${tracks[index].id}-$index" }) { index ->
                            val track = tracks[index]
                            var showTrackActions by remember(track.id) { mutableStateOf(false) }
                            Row(
                                Modifier.fillMaxWidth().heightIn(min = 68.dp).graphicsLayer {
                                    translationY = if (draggedIndex == index) dragOffset else 0f
                                    scaleX = if (draggedIndex == index) 1.025f else 1f
                                    scaleY = if (draggedIndex == index) 1.025f else 1f
                                    alpha = if (draggedIndex == index) 0.94f else 1f
                                }.clip(RoundedCornerShape(18.dp))
                                    .background(
                                        if (index == currentIndex) Brush.linearGradient(
                                            listOf(AccentColor.copy(alpha = 0.25f), Violet.copy(alpha = 0.18f), Color.White.copy(alpha = 0.045f))
                                        ) else Brush.linearGradient(
                                            listOf(Color.White.copy(alpha = 0.065f), Color.White.copy(alpha = 0.025f))
                                        )
                                    )
                                    .border(
                                        1.dp,
                                        if (draggedIndex == index) AccentColor.copy(alpha = 0.78f)
                                        else if (index == currentIndex) AccentColor.copy(alpha = 0.52f)
                                        else Color.White.copy(alpha = 0.055f),
                                        RoundedCornerShape(18.dp)
                                    )
                                    .hapticClickable(hapticsEnabled = hapticsEnabled) { onSelect(index) }
                                    .padding(horizontal = 10.dp, vertical = 9.dp),
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Box(
                                    Modifier.size(46.dp).clip(RoundedCornerShape(12.dp)),
                                    contentAlignment = Alignment.Center
                                ) {
                                    TrackArtwork(
                                        track.coverPath?.let { Uri.fromFile(File(it)).toString() } ?: track.coverUrl,
                                        Modifier.fillMaxSize().clip(RoundedCornerShape(12.dp))
                                    )
                                    if (index == currentIndex) {
                                        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.48f)), contentAlignment = Alignment.Center) {
                                            Icon(Icons.Default.PlayArrow, null, tint = Color.White, modifier = Modifier.size(25.dp))
                                        }
                                    }
                                }
                                Column(Modifier.weight(1f).padding(start = 11.dp, end = 6.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                    Text(
                                        track.title,
                                        color = MaterialTheme.colorScheme.onBackground,
                                        maxLines = 1,
                                        fontWeight = if (index == currentIndex) FontWeight.Bold else FontWeight.Medium
                                    )
                                    Text(track.artist, color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.54f), style = MaterialTheme.typography.bodySmall, maxLines = 1)
                                    if (index == currentIndex) {
                                        Text("ВОСПРОИЗВОДИТСЯ", color = AccentColor, style = MaterialTheme.typography.labelSmall,
                                            letterSpacing = 0.8.sp, maxLines = 1)
                                    }
                                }
                                Icon(
                                    Icons.Default.DragHandle,
                                    "Перетащить трек",
                                    tint = if (draggedIndex == index) AccentColor else Color.White.copy(alpha = 0.46f),
                                    modifier = Modifier.padding(horizontal = 3.dp).size(22.dp).pointerInput(track.id) {
                                        detectDragGesturesAfterLongPress(
                                            onDragStart = {
                                                draggedIndex = index
                                                dragOffset = 0f
                                            },
                                            onDragEnd = {
                                                stopAutoScroll()
                                                draggedIndex = -1
                                                dragOffset = 0f
                                            },
                                            onDragCancel = {
                                                stopAutoScroll()
                                                draggedIndex = -1
                                                dragOffset = 0f
                                            },
                                            onDrag = { change, amount ->
                                                change.consume()
                                                if (draggedIndex !in tracks.indices) return@detectDragGesturesAfterLongPress
                                                dragOffset += amount.y
                                                val draggedItem = listState.layoutInfo.visibleItemsInfo.firstOrNull { it.index == draggedIndex }
                                                if (draggedItem != null) {
                                                    val center = draggedItem.offset + draggedItem.size / 2 + dragOffset
                                                    updateAutoScroll(center)
                                                    val target = listState.layoutInfo.visibleItemsInfo
                                                        .firstOrNull { center >= it.offset && center <= it.offset + it.size }
                                                        ?.index
                                                    if (target != null && target != draggedIndex) {
                                                        onMove(draggedIndex, target)
                                                        draggedIndex = target
                                                        dragOffset = 0f
                                                    }
                                                }
                                            }
                                        )
                                    }
                                )
                                Box {
                                    HapticIconButton(hapticsEnabled = hapticsEnabled, onClick = { showTrackActions = true }, modifier = Modifier.size(34.dp)) {
                                        Icon(Icons.Default.MoreHoriz, "Действия с треком", tint = Color.White.copy(alpha = 0.62f))
                                    }
                                    DropdownMenu(expanded = showTrackActions, onDismissRequest = { showTrackActions = false }) {
                                        DropdownMenuItem(
                                            text = { Text("Играть следующим") },
                                            enabled = index > currentIndex + 1,
                                            onClick = {
                                                onMove(index, currentIndex + 1)
                                                showTrackActions = false
                                            }
                                        )
                                        DropdownMenuItem(
                                            text = { Text("Убрать из очереди", color = Color(0xFFFF8B9A)) },
                                            onClick = {
                                                onRemove(index)
                                                showTrackActions = false
                                            }
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private fun formatTime(milliseconds: Long): String {
    val totalSeconds = (milliseconds / 1000L).coerceAtLeast(0L)
    return "%d:%02d".format(totalSeconds / 60L, totalSeconds % 60L)
}

private fun formatLibraryDuration(milliseconds: Long): String {
    val totalSeconds = (milliseconds / 1000L).coerceAtLeast(0L)
    val hours = totalSeconds / 3600L
    val minutes = (totalSeconds % 3600L) / 60L
    val seconds = totalSeconds % 60L
    return if (hours > 0L) "%d:%02d:%02d".format(hours, minutes, seconds)
    else "%d:%02d".format(minutes, seconds)
}

