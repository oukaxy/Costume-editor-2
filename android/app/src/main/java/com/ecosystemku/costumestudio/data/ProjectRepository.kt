package com.ecosystemku.costumestudio.data

import com.ecosystemku.costumestudio.model.CostumeProject
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.io.File
import java.io.InputStream
import java.util.UUID
import java.util.zip.ZipInputStream

class ProjectRepository(private val projectsRoot: File) {

    private val json = Json {
        prettyPrint = true
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    init {
        projectsRoot.mkdirs()
    }

    fun listProjects(): List<CostumeProject> {
        val dirs = projectsRoot.listFiles { f -> f.isDirectory } ?: return emptyList()
        return dirs.mapNotNull { dir ->
            val file = File(dir, "project.json")
            if (!file.isFile) return@mapNotNull null
            runCatching { json.decodeFromString(CostumeProject.serializer(), file.readText()) }.getOrNull()
        }.sortedByDescending { it.updatedAtEpochMs }
    }

    fun loadProject(projectId: String): CostumeProject? {
        val file = File(projectDir(projectId), "project.json")
        if (!file.isFile) return null
        return runCatching {
            json.decodeFromString(CostumeProject.serializer(), file.readText())
        }.getOrNull()
    }

    fun saveProject(project: CostumeProject): CostumeProject {
        val dir = projectDir(project.id).apply { mkdirs() }
        val updated = project.copy(updatedAtEpochMs = System.currentTimeMillis())
        File(dir, "project.json").writeText(json.encodeToString(CostumeProject.serializer(), updated))
        return updated
    }

    fun deleteProject(projectId: String) {
        projectDir(projectId).deleteRecursively()
    }

    fun duplicateProject(sourceId: String, newName: String): CostumeProject? {
        val src = loadProject(sourceId) ?: return null
        val newId = UUID.randomUUID().toString().take(8)
        val srcDir = projectDir(sourceId)
        val dstDir = projectDir(newId).apply { mkdirs() }
        srcDir.copyRecursively(dstDir, overwrite = true)

        val oldPrefix = srcDir.absolutePath
        val newPrefix = dstDir.absolutePath
        val remappedItems = src.customItems.map { item ->
            val nextPath = if (item.sourcePngPath.startsWith(oldPrefix)) {
                newPrefix + item.sourcePngPath.removePrefix(oldPrefix)
            } else {
                item.sourcePngPath
            }
            item.copy(sourcePngPath = nextPath)
        }
        val dup = src.copy(
            id = newId,
            name = newName,
            baseModelDir = File(dstDir, "base_model").absolutePath,
            customItems = remappedItems,
            updatedAtEpochMs = System.currentTimeMillis()
        )
        return saveProject(dup)
    }

    fun createProjectFromZip(name: String, zipStream: InputStream): Result<CostumeProject> {
        val id = UUID.randomUUID().toString().take(8)
        val dir = projectDir(id)
        val baseDir = File(dir, "base_model").apply { mkdirs() }
        File(dir, "items").mkdirs()

        return runCatching {
            extractZipSafely(zipStream, baseDir)
            val modelRoot = locateModelRoot(baseDir)
                ?: error("ZIP tidak mengandung file *.model3.json dan *.moc3 yang valid.")
            validateAndRepairTextures(modelRoot, baseDir)
            val project = CostumeProject(
                id = id,
                name = name.ifBlank { "Kostum Baru" },
                baseModelDir = modelRoot.absolutePath,
                updatedAtEpochMs = System.currentTimeMillis()
            )
            saveProject(project)
        }.onFailure {
            dir.deleteRecursively()
        }
    }

    private fun validateAndRepairTextures(modelRoot: File, extractRoot: File) {
        val model3File = modelRoot.listFiles()
            ?.firstOrNull { it.isFile && it.name.endsWith(".model3.json") }
            ?: return
        val rootObj = runCatching {
            json.parseToJsonElement(model3File.readText()).jsonObject
        }.getOrNull() ?: return
        val textures = rootObj["FileReferences"]
            ?.jsonObject
            ?.get("Textures")
            ?.jsonArray
            ?.mapNotNull { runCatching { it.jsonPrimitive.content }.getOrNull() }
            .orEmpty()

        for (texRel in textures) {
            val normalizedRel = texRel.replace('\\', '/')
            val expected = File(modelRoot, normalizedRel)
            if (expected.isFile) continue
            val fileName = File(normalizedRel).name
            val candidate = findFileIgnoreCase(extractRoot, fileName)
            if (candidate != null) {
                expected.parentFile?.mkdirs()
                candidate.copyTo(expected, overwrite = true)
            } else {
                error(
                    "ZIP tidak lengkap: tekstur '$texRel' tidak ditemukan di dalam ZIP. " +
                        "Pastikan folder textures/ ikut dikompres bersama Character.moc3 dan Character.model3.json."
                )
            }
        }
    }

    fun itemsDir(projectId: String): File = File(projectDir(projectId), "items").apply { mkdirs() }

    fun projectDir(projectId: String): File = File(projectsRoot, projectId)

    companion object {
        /**
         * Extract ZIP safely guarding against Zip-Slip directory traversal.
         */
        fun extractZipSafely(zipStream: InputStream, targetDir: File) {
            val canonicalTarget = targetDir.canonicalFile
            ZipInputStream(zipStream).use { zis ->
                while (true) {
                    val entry = zis.nextEntry ?: break
                    val safeName = entry.name.replace('\\', '/')
                    val outFile = File(canonicalTarget, safeName).canonicalFile
                    if (!outFile.path.startsWith(canonicalTarget.path + File.separator) &&
                        outFile.path != canonicalTarget.path
                    ) {
                        throw SecurityException("Blocked Zip-Slip entry: ${entry.name}")
                    }
                    if (entry.isDirectory) {
                        outFile.mkdirs()
                    } else {
                        outFile.parentFile?.mkdirs()
                        outFile.outputStream().use { out -> zis.copyTo(out) }
                    }
                    zis.closeEntry()
                }
            }
        }

        private fun findFileIgnoreCase(root: File, fileName: String): File? {
            return root.walkTopDown()
                .maxDepth(4)
                .firstOrNull { it.isFile && it.name.equals(fileName, ignoreCase = true) }
        }

        private fun locateModelRoot(root: File): File? {
            if (hasModelFiles(root)) return root
            return root.walkTopDown()
                .maxDepth(3)
                .firstOrNull { it.isDirectory && hasModelFiles(it) }
        }

        private fun hasModelFiles(dir: File): Boolean {
            val files = dir.listFiles() ?: return false
            val hasModel3 = files.any { it.isFile && it.name.endsWith(".model3.json") }
            val hasMoc3 = files.any { it.isFile && it.name.endsWith(".moc3") }
            return hasModel3 && hasMoc3
        }
    }
}
