package saito.app

import android.content.ContentProvider
import android.content.ContentValues
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import java.io.File
import java.io.FileNotFoundException

/**
 * Signature-protected read-only ContentProvider exposed by the Stable Android app (`top.exessrhub.saito`)
 * so the separate Canary app (`top.exessrhub.saito.canary`, signed with the same release keystore) can
 * automatically import stowed ROMs (`.stowed/roms/`) and builds (`builds/`) without prompting or asking the
 * player to re-import their Legacy Collection ROMs.
 *
 * Security invariants:
 * - Protected by `top.exessrhub.saito.permission.READ_DATA` with `android:protectionLevel="signature"`.
 * - Read-only (`insert`/`update`/`delete` always throw `UnsupportedOperationException`).
 * - Strictly allowlists `.stowed/roms/` and `builds/` relative paths with canonical-path containment checks.
 */
class SaitoDataProvider : ContentProvider() {
    companion object {
        const val AUTHORITY_STABLE = "top.exessrhub.saito.data"
        const val PATH_MANIFEST = "manifest"
        const val PATH_FILE = "file"
        const val PARAM_PATH = "path"
        const val COL_REL_PATH = "rel_path"
        const val COL_SIZE = "size"

        private val ALLOWED_PREFIXES = listOf(".stowed/roms/", "builds/")
    }

    override fun onCreate(): Boolean = true

    private fun saitoRoot(): File? = context?.filesDir?.let { File(it, "saito") }

    private fun resolveAllowedFile(relPath: String): File? {
        val normalized = relPath.replace('\\', '/').trimStart('/')
        if (normalized.isEmpty() || normalized.contains("..") || normalized.endsWith(".part")) {
            return null
        }
        val prefix = ALLOWED_PREFIXES.firstOrNull { normalized.startsWith(it) } ?: return null
        val root = saitoRoot() ?: return null
        val allowedRoot = File(root, prefix.trimEnd('/')).canonicalFile
        val target = File(root, normalized).canonicalFile
        val rootPrefix = allowedRoot.path + File.separator
        if (!target.path.startsWith(rootPrefix) || !target.isFile) {
            return null
        }
        return target
    }

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor? {
        if (uri.pathSegments.firstOrNull() != PATH_MANIFEST) {
            return null
        }
        val cursor = MatrixCursor(arrayOf(COL_REL_PATH, COL_SIZE))
        val root = saitoRoot() ?: return cursor
        for (prefix in ALLOWED_PREFIXES) {
            val baseDir = File(root, prefix.trimEnd('/'))
            if (!baseDir.isDirectory) continue
            val baseCanonical = baseDir.canonicalFile
            val basePath = baseCanonical.path + File.separator
            baseCanonical.walkTopDown().forEach { file ->
                if (!file.isFile || file.name.endsWith(".part")) return@forEach
                val canonical = runCatching { file.canonicalFile }.getOrNull() ?: return@forEach
                if (!canonical.path.startsWith(basePath)) return@forEach
                val sub = canonical.path.removePrefix(basePath).replace(File.separatorChar, '/')
                cursor.addRow(arrayOf("$prefix$sub", canonical.length()))
            }
        }
        return cursor
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") {
            throw SecurityException("SaitoDataProvider is read-only")
        }
        if (uri.pathSegments.firstOrNull() != PATH_FILE) {
            throw FileNotFoundException("Unsupported URI: $uri")
        }
        val relPath = uri.getQueryParameter(PARAM_PATH)
            ?: throw FileNotFoundException("Missing path parameter")
        val target = resolveAllowedFile(relPath)
            ?: throw FileNotFoundException("Disallowed or missing file: $relPath")
        return ParcelFileDescriptor.open(target, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun getType(uri: Uri): String = "application/octet-stream"

    override fun insert(uri: Uri, values: ContentValues?): Uri? {
        throw UnsupportedOperationException("SaitoDataProvider is read-only")
    }

    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int {
        throw UnsupportedOperationException("SaitoDataProvider is read-only")
    }

    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?): Int {
        throw UnsupportedOperationException("SaitoDataProvider is read-only")
    }
}
