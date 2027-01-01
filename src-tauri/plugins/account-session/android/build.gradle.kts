import javax.inject.Inject
import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.gradle.process.ExecOperations
import java.io.File

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

abstract class BuildSingBox @Inject constructor(
    private val execOperations: ExecOperations,
) : DefaultTask() {
    @get:InputDirectory
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sourceDirectory: DirectoryProperty

    @get:Input
    abstract val ndkHome: Property<String>

    @get:Input
    abstract val androidAbis: Property<String>

    @get:OutputDirectory
    abstract val outputDirectory: DirectoryProperty

    @TaskAction
    fun build() {
        val isWindows = org.gradle.internal.os.OperatingSystem.current().isWindows
        if (isWindows) {
            // Windows 本机构建：与 build.sh android 分支等价的 Go 交叉编译，免去 bash 依赖。
            val goExe = System.getenv("GO_EXE")?.takeIf { it.isNotBlank() } ?: "go"
            val ndk = ndkHome.get()
            require(ndk.isNotBlank()) { "NDK_HOME is required to build the sing-box sidecar" }
            val clangDir = File(ndk, "toolchains/llvm/prebuilt/windows-x86_64/bin")
            require(clangDir.isDirectory) { "NDK clang not found under ${clangDir.absolutePath}" }
            data class AbiSpec(val goarch: String, val triple: String, val goarm: String?)
            val specs = mapOf(
                "arm64-v8a" to AbiSpec("arm64", "aarch64-linux-android", null),
                "armeabi-v7a" to AbiSpec("arm", "armv7a-linux-androideabi", "7"),
                "x86_64" to AbiSpec("amd64", "x86_64-linux-android", null),
                "x86" to AbiSpec("386", "i686-linux-android", null),
            )
            val requested = androidAbis.get().split(",").map { it.trim() }
                .filter { it.isNotEmpty() && specs.containsKey(it) }
            val abis = requested.ifEmpty { listOf("arm64-v8a") }
            val outDir = outputDirectory.get().asFile
            for (abi in abis) {
                val spec = specs.getValue(abi)
                val outDirAbi = File(outDir, abi).apply { mkdirs() }
                val outSo = File(outDirAbi, "libdiehao_sing_box.so")
                execOperations.exec {
                    executable(goExe)
                    workingDir(sourceDirectory)
                    args(
                        "build",
                        "-mod=readonly",
                        "-trimpath",
                        "-buildvcs=false",
                        "-ldflags=-s -w",
                        "-tags=with_quic,with_utls",
                        "-buildmode=c-shared",
                        "-o",
                        outSo.absolutePath,
                        ".",
                    )
                    environment("GOOS", "android")
                    environment("GOARCH", spec.goarch)
                    if (spec.goarm != null) environment("GOARM", spec.goarm)
                    environment("CGO_ENABLED", "1")
                    environment("CC", File(clangDir, "${spec.triple}24-clang${if (org.gradle.internal.os.OperatingSystem.current().isWindows) ".cmd" else ""}").absolutePath)
                    environment("CGO_LDFLAGS", "-Wl,-z,max-page-size=16384")
                }
                File(outDirAbi, "libdiehao_sing_box.h").delete()
            }
        } else {
            execOperations.exec {
                commandLine("bash", sourceDirectory.file("build.sh").get().asFile, "android", outputDirectory.get().asFile)
                if (ndkHome.get().isNotEmpty()) environment("NDK_HOME", ndkHome.get())
                if (androidAbis.get().isNotEmpty()) environment("SINGBOX_ANDROID_ABIS", androidAbis.get())
            }
        }
    }
}

android {
    namespace = "com.ldjx.accountmanager.session"
    compileSdk = 36

    defaultConfig {
        minSdk = 24
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

}

androidComponents.onVariants { variant ->
    val task = tasks.register<BuildSingBox>("build${variant.name.replaceFirstChar { it.uppercaseChar() }}SingBox") {
        sourceDirectory.set(layout.projectDirectory.dir("../../../mobile-sing-box"))
        ndkHome.set(providers.environmentVariable("NDK_HOME").orElse(
            providers.environmentVariable("ANDROID_NDK_HOME"),
        ).orElse(providers.environmentVariable("ANDROID_NDK_ROOT")).orElse(""))
        androidAbis.set(providers.environmentVariable("SINGBOX_ANDROID_ABIS").orElse(""))
    }
    variant.sources.jniLibs?.addGeneratedSourceDirectory(task, BuildSingBox::outputDirectory)
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_17
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.activity:activity-ktx:1.9.3")
    implementation("androidx.browser:browser:1.8.0")
    implementation("androidx.webkit:webkit:1.18.0")
    implementation("com.journeyapps:zxing-android-embedded:4.3.0")
    implementation(project(":tauri-android"))
}
