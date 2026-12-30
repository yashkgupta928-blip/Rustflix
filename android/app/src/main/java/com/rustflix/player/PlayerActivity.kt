package com.rustflix.player

import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.ui.PlayerView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class PlayerActivity : AppCompatActivity() {

    private var player: ExoPlayer? = null
    private var mediaId: Long = -1L
    private val progressHandler = Handler(Looper.getMainLooper())

    private val saveProgressRunnable = object : Runnable {
        override fun run() {
            persistProgress()
            progressHandler.postDelayed(this, 10_000L)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_player)

        mediaId = intent.getLongExtra("media_id", -1L)
        val startOver = intent.getBooleanExtra("start_over", false)
        if (mediaId < 0) {
            finish()
            return
        }

        val playerView = findViewById<PlayerView>(R.id.playerView)
        val core = (application as RustflixApp).core

        lifecycleScope.launch {
            val (item, playbackUrl) = withContext(Dispatchers.IO) {
                core.getMediaItem(mediaId) to core.getPlaybackUrl(mediaId)
            }

            // Attach external sidecar subtitles (.srt, .ass, .vtt) from Local or SMB proxy
            val subConfigs = item.externalSubtitles.map { sub ->
                MediaItem.SubtitleConfiguration.Builder(Uri.parse(sub.uri))
                    .setMimeType(sub.mimeType)
                    .setLabel(sub.label)
                    .apply { sub.language?.let { setLanguage(it) } }
                    .setSelectionFlags(C.SELECTION_FLAG_DEFAULT)
                    .build()
            }

            val mediaItem = MediaItem.Builder()
                .setUri(Uri.parse(playbackUrl))
                .setSubtitleConfigurations(subConfigs)
                .build()

            val exo = ExoPlayer.Builder(this@PlayerActivity).build()
            player = exo
            playerView.player = exo
            exo.setMediaItem(mediaItem)
            if (!startOver && item.positionMs > 30_000 && !item.watched) {
                exo.seekTo(item.positionMs)
            }
            exo.prepare()
            exo.playWhenReady = true

            progressHandler.postDelayed(saveProgressRunnable, 10_000L)
        }
    }

    private fun persistProgress() {
        val exo = player ?: return
        val pos = exo.currentPosition
        val dur = exo.duration.coerceAtLeast(0L)
        if (dur <= 0L) return
        val core = (application as RustflixApp).core
        lifecycleScope.launch(Dispatchers.IO) {
            runCatching { core.savePlaybackProgress(mediaId, pos, dur) }
        }
    }

    override fun onPause() {
        super.onPause()
        progressHandler.removeCallbacks(saveProgressRunnable)
        persistProgress()
        player?.pause()
    }

    override fun onDestroy() {
        super.onDestroy()
        progressHandler.removeCallbacks(saveProgressRunnable)
        player?.release()
        player = null
    }
}
