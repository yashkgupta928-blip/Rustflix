package com.rustflix.player

import android.os.Bundle
import android.widget.Button
import android.widget.EditText
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class SettingsActivity : AppCompatActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_settings)

        val etKey = findViewById<EditText>(R.id.etTmdbApiKey)
        val core = (application as RustflixApp).core

        lifecycleScope.launch {
            val current = withContext(Dispatchers.IO) { core.getTmdbApiKey() }
            etKey.setText(current)
        }

        findViewById<Button>(R.id.btnSaveSettings).setOnClickListener {
            val key = etKey.text.toString().trim()
            lifecycleScope.launch {
                withContext(Dispatchers.IO) { core.setTmdbApiKey(key) }
                Toast.makeText(this@SettingsActivity, "TMDB API key saved.", Toast.LENGTH_SHORT).show()
                finish()
            }
        }
    }
}
