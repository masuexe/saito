package saito.app

import android.content.Context
import android.net.Uri
import android.util.Log
import java.io.File
import java.io.FileOutputStream

/**
 * Automatically imports stowed ROMs (`.stowed/roms/`) and initial builds (`builds/`) from the Stable
 * Android app (`top.exessrhub.saito`) into Canary's private app directory via [SaitoDataProvider].
 *
 * Runs silently on Canary startup before native code loads games:
 * - If Stable is not installed or predates [SaitoDataProvider], returns immediately without error.
 * - `.stowed/roms/`: syncs any missing or size-mismatched files atomically via `.part` + rename.
 * - `builds/`: one-time seed guarded by `.stable-builds-seeded` so edits/deletions in Canary stick.
 */
object SaitoStableSync {
    private const val TAG = "SaitoStableSync"
    private const val BUILDS_SEEDED_MARKER = ".stable-builds-seeded"

    @JvmStatic
    fun syncIfNeeded(context: Context) {
        if (!context.packageName.endsWith(".canary")) {
            return
        }
        runCatching {
            val resolver = context.contentResolver
            val manifestUri = Uri.Builder()
                .scheme("content")
                .authority(SaitoDataProvider.AUTHORITY_STABLE)
                .appendPath(SaitoDataProvider.PATH_MANIFEST)
                .build()

            val entries = mutableListOf<Pair<String, Long>>()
            resolver.query(manifestUri, null, null, null, null)?.use { cursor ->
                val pathIdx = cursor.getColumnIndex(SaitoDataProvider.COL_REL_PATH)
                val sizeIdx = cursor.getColumnIndex(SaitoDataProvider.COL_SIZE)
                if (pathIdx < 0 || sizeIdx < 0) return
                while (cursor.moveToNext()) {
                    val relPath = cursor.getString(pathIdx) ?: continue
                    val size = cursor.getLong(sizeIdx)
                    entries.add(relPath to size)
                }
            } ?: return

            if (entries.isEmpty()) return

            val saitoRoot = File(context.filesDir, "saito")
            if (!saitoRoot.exists()) saitoRoot.mkdirs()
            val buildsMarker = File(saitoRoot, BUILDS_SEEDED_MARKER)
            val seedBuilds = !buildsMarker.exists()
            var copiedAnyBuild = false

            for ((relPath, expectedSize) in entries) {
                val normalized = relPath.replace('\\', '/').trimStart('/')
                if (normalized.contains("..") || normalized.endsWith(".part")) continue
                val isRom = normalized.startsWith(".stowed/roms/")
                val isBuild = normalized.startsWith("builds/")
                if (!isRom && !(isBuild && seedBuilds)) continue

                val dst = File(saitoRoot, normalized)
                if (dst.isFile && (!isRom || dst.length() == expectedSize)) {
                    continue
                }
                dst.parentFile?.mkdirs()
                val fileUri = Uri.Builder()
                    .scheme("content")
                    .authority(SaitoDataProvider.AUTHORITY_STABLE)
                    .appendPath(SaitoDataProvider.PATH_FILE)
                    .appendQueryParameter(SaitoDataProvider.PARAM_PATH, normalized)
                    .build()

                val part = File(dst.parentFile, "${dst.name}.part")
                val ok = runCatching {
                    resolver.openInputStream(fileUri)?.use { input ->
                        FileOutputStream(part).use { output ->
                            input.copyTo(output, bufferSize = 64 * 1024)
                            output.flush()
                        }
                    } ?: return@runCatching false
                    if (dst.exists()) dst.delete()
                    part.renameTo(dst)
                }.getOrElse {
                    part.delete()
                    false
                }
                if (ok && isBuild) {
                    copiedAnyBuild = true
                }
            }

            if (seedBuilds && (copiedAnyBuild || entries.any { it.first.startsWith("builds/") })) {
                runCatching { buildsMarker.writeText("1\n") }
            }
        }.onFailure { err ->
            Log.d(TAG, "Stable data sync skipped: ${err.message}")
        }
    }
}
