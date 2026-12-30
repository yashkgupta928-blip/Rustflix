package com.rustflix.player

import android.content.Intent
import android.os.Bundle
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.ImageView
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import coil.load
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.rustflix_core.MediaItem
import uniffi.rustflix_core.MediaKind

class DetailsActivity : AppCompatActivity() {

    private var mediaId: Long = -1L
    private var currentItem: MediaItem? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_details)

        mediaId = intent.getLongExtra("media_id", -1L)
        if (mediaId < 0) {
            finish()
            return
        }

        findViewById<Button>(R.id.btnPlay).setOnClickListener {
            launchPlayer(startOver = false)
        }
        findViewById<Button>(R.id.btnStartOver).setOnClickListener {
            launchPlayer(startOver = true)
        }
        findViewById<Button>(R.id.btnFixMatch).setOnClickListener {
            showManualRematchDialog()
        }
    }

    override fun onResume() {
        super.onResume()
        loadDetails()
    }

    private fun loadDetails() {
        val core = (application as RustflixApp).core
        lifecycleScope.launch {
            val item = withContext(Dispatchers.IO) { core.getMediaItem(mediaId) }
            currentItem = item

            findViewById<ImageView>(R.id.imgBackdrop).load(item.backdropUrl ?: item.posterUrl)
            findViewById<TextView>(R.id.tvDetailTitle).text = item.title
            val meta = buildString {
                item.year?.let { append(it) }
                item.rating?.let { append(" • ★ %.1f".format(it)) }
                append(" • ${item.fileName}")
                if (item.externalSubtitles.isNotEmpty()) {
                    append(" • ${item.externalSubtitles.size} ext. subs")
                }
            }
            findViewById<TextView>(R.id.tvDetailMeta).text = meta
            findViewById<TextView>(R.id.tvDetailOverview).text =
                item.overview.ifBlank { "No metadata yet. Use Fix Match (TMDB) to identify this file." }

            val btnPlay = findViewById<Button>(R.id.btnPlay)
            val btnStartOver = findViewById<Button>(R.id.btnStartOver)
            if (item.positionMs > 30_000 && !item.watched) {
                btnPlay.text = "Resume (${formatTime(item.positionMs)})"
                btnStartOver.visibility = View.VISIBLE
            } else {
                btnPlay.text = "Play"
                btnStartOver.visibility = View.GONE
            }
        }
    }

    private fun launchPlayer(startOver: Boolean) {
        val intent = Intent(this, PlayerActivity::class.java)
        intent.putExtra("media_id", mediaId)
        intent.putExtra("start_over", startOver)
        startActivity(intent)
    }

    private fun showManualRematchDialog() {
        val item = currentItem ?: return
        val input = EditText(this).apply {
            setText(item.title)
            hint = "Search TMDB title..."
        }
        AlertDialog.Builder(this)
            .setTitle("Fix Match on TMDB")
            .setView(input)
            .setPositiveButton("Search Movie") { _, _ ->
                searchAndPick(input.text.toString(), MediaKind.MOVIE)
            }
            .setNeutralButton("Search TV Show") { _, _ ->
                searchAndPick(input.text.toString(), MediaKind.EPISODE)
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun searchAndPick(query: String, kind: MediaKind) {
        val core = (application as RustflixApp).core
        lifecycleScope.launch {
            val candidates = runCatching {
                withContext(Dispatchers.IO) { core.searchTmdbManual(query, kind) }
            }.getOrElse { err ->
                Toast.makeText(this@DetailsActivity, err.message ?: "TMDB search failed", Toast.LENGTH_LONG).show()
                return@launch
            }

            if (candidates.isEmpty()) {
                Toast.makeText(this@DetailsActivity, "No TMDB results found.", Toast.LENGTH_SHORT).show()
                return@launch
            }

            val labels = candidates.map { c ->
                val y = c.year?.let { " ($it)" } ?: ""
                "${c.title}$y"
            }.toTypedArray()

            AlertDialog.Builder(this@DetailsActivity)
                .setTitle("Select Match")
                .setItems(labels) { _, which ->
                    val chosen = candidates[which]
                    lifecycleScope.launch {
                        withContext(Dispatchers.IO) {
                            core.applyManualMatch(mediaId, chosen.tmdbId, chosen.mediaKind)
                        }
                        loadDetails()
                    }
                }
                .show()
        }
    }

    private fun formatTime(ms: Long): String {
        val totalSec = ms / 1000
        val h = totalSec / 3600
        val m = (totalSec % 3600) / 60
        val s = totalSec % 60
        return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%02d:%02d".format(m, s)
    }
}
