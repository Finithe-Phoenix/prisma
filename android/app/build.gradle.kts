// android/app/build.gradle.kts — Prisma launcher app (Fase 3 skeleton).

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

val probeDir = providers.gradleProperty("prismaProbeDir").orNull?.let { file(it) }

val wineDir = providers.gradleProperty("prismaWineDir").orNull?.let { file(it) }
require(wineDir == null || probeDir == null)

android {
    namespace = "dev.prismaemu.app"
    compileSdk = 35

    val prismaDebugKeystore = rootProject.file("prisma-debug.keystore")
    signingConfigs {
        if (prismaDebugKeystore.exists()) {
            create("prismaDebug") {
                storeFile = prismaDebugKeystore
                storePassword = "android"
                keyAlias = "androiddebugkey"
                keyPassword = "android"
            }
        }
    }

    defaultConfig {
        applicationId = "dev.prismaemu.app"
        minSdk = 29  // Android 10 — required for our W^X / MAP_JIT story
        targetSdk = 35
        buildConfigField("boolean", "PRISMA_PROBE", "false")
        versionCode = 1
        versionName = "0.0.1"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        ndk {
            // We translate to ARM64; no 32-bit ARM, no x86 (already
            // covered by the guest emulation we're building).
            abiFilters += listOf("arm64-v8a")
        }
    }

    buildTypes {
        debug {
            isMinifyEnabled = false
            isJniDebuggable = true   // critical for our JIT pages.
            if (prismaDebugKeystore.exists()) {
                signingConfig = signingConfigs.getByName("prismaDebug")
            }
            if (wineDir != null) {
                applicationIdSuffix = ".wine"
                versionNameSuffix = "-wine"
            } else if (probeDir != null) {
                applicationIdSuffix = ".probe"
                buildConfigField("boolean", "PRISMA_PROBE", "true")
            } else {
                ndk { abiFilters += "x86_64" }
            }
        }
        release {
            isMinifyEnabled = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    wineDir?.let { dir ->
        defaultConfig.testInstrumentationRunner = "dev.prismaemu.app.WineTest"
        sourceSets.getByName("androidTest").java.srcDir("src/wineTest/java")
        sourceSets.getByName("androidTest").assets.srcDir(dir.resolve("testAssets"))
        sourceSets.getByName("test").java.srcDir("src/wineUnit/java")
        packaging.jniLibs.useLegacyPackaging = true
        packaging.jniLibs.keepDebugSymbols += "**/libpw_*.so"
        sourceSets.getByName("debug").apply {
            manifest.srcFile("src/wine/AndroidManifest.xml")
            java.srcDir("src/wine/java")
            jniLibs.srcDir(dir.resolve("jniLibs"))
            assets.srcDir(dir.resolve("assets"))
        }
    }
    probeDir?.let { dir ->
        sourceSets.getByName("debug").apply {
            manifest.srcFile("src/probe/AndroidManifest.xml")
            jniLibs.srcDir(dir.resolve("jniLibs"))
            assets.srcDir(dir.resolve("assets"))
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
}

dependencies {
    implementation(libs.core.ktx)
    implementation(libs.lifecycle.runtime.ktx)
    implementation(libs.activity.compose)

    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.ui.graphics)
    implementation(libs.compose.ui.tooling.preview)
    implementation(libs.compose.material3)

    testImplementation(libs.junit)
}

// Task to automatically connect to the Docker Emulator before installing the debug build
tasks.register<Exec>("connectDockerEmulator") {
    group = "emulator"
    description = "Connects ADB to the Docker Android Emulator."
    commandLine("adb", "connect", "localhost:5555")
    isIgnoreExitValue = true
}

tasks.whenTaskAdded {
    if (probeDir == null && wineDir == null && name.startsWith("install") && name.endsWith("Debug")) {
        dependsOn("connectDockerEmulator")
    }
}
