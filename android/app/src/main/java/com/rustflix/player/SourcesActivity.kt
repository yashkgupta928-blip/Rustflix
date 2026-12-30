package com.rustflix.player

import android.os.Bundle
import android.widget.Button
import android.widget.EditText
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

class SourcesActivity : AppCompatActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_sources)

        val core = (application as RustflixApp).core

        findViewById<Button>(R.id.btnAddLocal).setOnClickListener {
            val path = findViewById<EditText>(R.id.etLocalPath).text.toString().trim()
            if (path.isNotEmpty()) {
                lifecycleScope.launch {
                    withContext(Dispatchers.IO) { core.addLocalFolder(path) }
                    Toast.makeText(this@SourcesActivity, "Local folder added.", Toast.LENGTH_SHORT).show()
                    refreshSourcesList()
                }
            }
        }

        findViewById<Button>(R.id.btnAddSmb).setOnClickListener {
            val name = findViewById<EditText>(R.id.etSmbName).text.toString().trim().ifEmpty { "SMB Share" }
            val host = findViewById<EditText>(R.id.etSmbHost).text.toString().trim()
            val share = findViewById<EditText>(R.id.etSmbShare).text.toString().trim()
            val subPath = findViewById<EditText>(R.id.etSmbPath).text.toString().trim()
            val user = findViewById<EditText>(R.id.etSmbUser).text.toString().trim()
            val pass = findViewById<EditText>(R.id.etSmbPass).text.toString()

            if (host.isEmpty() || share.isEmpty()) {
                Toast.makeText(this, "Host and Share Name are required.", Toast.LENGTH_SHORT).show()
                return@setOnClickListener
            }

            lifecycleScope.launch {
                withContext(Dispatchers.IO) {
                    core.addSmbShare(name, host, 445u, share, subPath, user, pass)
                }
                Toast.makeText(this@SourcesActivity, "SMB share saved.", Toast.LENGTH_SHORT).show()
                refreshSourcesList()
            }
        }

        refreshSourcesList()
    }

    private fun refreshSourcesList() {
        val core = (application as RustflixApp).core
        val tvList = findViewById<TextView>(R.id.tvSavedSources)
        lifecycleScope.launch {
            val summary = withContext(Dispatchers.IO) {
                val locals = core.listLocalFolders()
                val smbs = core.listSmbShares()
                buildString {
                    appendLine("Saved Local Folders (${locals.size}):")
                    locals.forEach { appendLine(" • $it") }
                    appendLine()
                    appendLine("Saved SMB Shares (${smbs.size}):")
                    smbs.forEach { appendLine(" • ${it.name}: smb://${it.host}/${it.shareName}/${it.basePath}") }
                }
            }
            tvList.text = summary
        }
    }
}
