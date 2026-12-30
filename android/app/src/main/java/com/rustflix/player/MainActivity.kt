package com.rustflix.player

import android.content.Intent
import android.os.Bundle
import android.view.View
import android.widget.Button
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.rustflix_core.MediaItem

class MainActivity : AppCompatActivity() {

    private lateinit var tvStatus: TextView
    private lateinit var continueAdapter: MediaCardAdapter
    private lateinit var moviesAdapter: MediaCardAdapter
    private lateinit var showsAdapter: MediaCardAdapter
    private lateinit var unidentifiedAdapter: MediaCardAdapter

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)

        tvStatus = findViewById(R.id.tvStatus)

        continueAdapter = setupRow(R.id.rvContinue)
        moviesAdapter = setupRow(R.id.rvMovies)
        showsAdapter = setupRow(R.id.rvShows)
        unidentifiedAdapter = setupRow(R.id.rvUnidentified)

        findViewById<Button>(R.id.btnSources).setOnClickListener {
            startActivity(Intent(this, SourcesActivity::class.java))
        }
        findViewById<Button>(R.id.btnSettings).setOnClickListener {
            startActivity(Intent(this, SettingsActivity::class.java))
        }
        findViewById<Button>(R.id.btnRescan).setOnClickListener {
            runScan()
        }
    }

    override fun onResume() {
        super.onResume()
        refreshLibrary()
    }

    private fun setupRow(recyclerId: Int): MediaCardAdapter {
        val rv = findViewById<RecyclerView>(recyclerId)
        rv.layoutManager = LinearLayoutManager(this, LinearLayoutManager.HORIZONTAL, false)
        val adapter = MediaCardAdapter(emptyList()) { item -> openDetails(item) }
        rv.adapter = adapter
        return adapter
    }

    private fun openDetails(item: MediaItem) {
        val intent = Intent(this, DetailsActivity::class.java)
        intent.putExtra("media_id", item.id)
        startActivity(intent)
    }

    private fun refreshLibrary() {
        val core = (application as RustflixApp).core
        lifecycleScope.launch {
            val sections = withContext(Dispatchers.IO) { core.getLibrarySections() }
            continueAdapter.submitList(sections.continueWatching)
            moviesAdapter.submitList(sections.movies)
            showsAdapter.submitList(sections.tvShows)
            unidentifiedAdapter.submitList(sections.unidentified)

            toggleSection(R.id.headerContinue, R.id.rvContinue, sections.continueWatching.isNotEmpty())
            toggleSection(R.id.headerUnidentified, R.id.rvUnidentified, sections.unidentified.isNotEmpty())

            val hasKey = withContext(Dispatchers.IO) { core.getTmdbApiKey().isNotBlank() }
            tvStatus.text = if (!hasKey) {
                "Tip: Add your TMDB API key in Settings, then add a Local/SMB source and press Rescan."
            } else {
                "Movies: ${sections.movies.size} • TV: ${sections.tvShows.size} • Unidentified: ${sections.unidentified.size}"
            }
        }
    }

    private fun toggleSection(headerId: Int, rvId: Int, visible: Boolean) {
        val v = if (visible) View.VISIBLE else View.GONE
        findViewById<View>(headerId).visibility = v
        findViewById<View>(rvId).visibility = v
    }

    private fun runScan() {
        val core = (application as RustflixApp).core
        tvStatus.text = "Scanning Local & SMB sources and scraping TMDB..."
        lifecycleScope.launch {
            val report = withContext(Dispatchers.IO) { core.scanAndScrapeAll() }
            tvStatus.text =
                "Scan complete: ${report.filesFound} files, ${report.newlyScraped} scraped, ${report.unidentifiedCount} unidentified."
            refreshLibrary()
        }
    }
}
