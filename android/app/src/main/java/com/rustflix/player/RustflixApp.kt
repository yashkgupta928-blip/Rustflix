package com.rustflix.player

import android.app.Application
import android.graphics.Bitmap
import coil.ImageLoader
import coil.ImageLoaderFactory
import coil.memory.MemoryCache
import uniffi.rustflix_core.RustflixCore
import java.io.File

class RustflixApp : Application(), ImageLoaderFactory {

    lateinit var core: RustflixCore
        private set

    override fun onCreate() {
        super.onCreate()
        val dbFile = File(filesDir, "rustflix.db")
        core = RustflixCore(dbFile.absolutePath)
    }

    // Cap Coil memory usage + use RGB_565 bitmaps for 1-2 GB RAM Android TV devices
    override fun newImageLoader(): ImageLoader {
        return ImageLoader.Builder(this)
            .bitmapConfig(Bitmap.Config.RGB_565)
            .memoryCache {
                MemoryCache.Builder(this)
                    .maxSizeBytes(16 * 1024 * 1024)
                    .build()
            }
            .crossfade(false)
            .build()
    }
}
