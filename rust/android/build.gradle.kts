plugins {
    alias(libs.plugins.androidApplication)
}

val runeDir = file(providers.gradleProperty("runeDir").get())
val staged = file("../target/android")
val probeAbi = providers.gradleProperty("probeAbi").getOrElse("arm64-v8a")
require(probeAbi in setOf("arm64-v8a", "x86_64"))
require(staged.resolve("jniLibs/$probeAbi/libgirabrani_ui.so").isFile) {
    "Build with ANDROID_ABI=$probeAbi bash bench/android.sh"
}

android {
    namespace = "dev.cmdrchara.girabrani"
    compileSdk = libs.versions.android.compileSdk.get().toInt()
    defaultConfig {
        applicationId = "dev.cmdrchara.girabrani"
        minSdk = libs.versions.android.minSdk.get().toInt()
        targetSdk = libs.versions.android.targetSdk.get().toInt()
        versionCode = 1
        versionName = "0.1-probe"
        // Never package a stale library left behind by a build for another device.
        ndk.abiFilters.add(probeAbi)
    }
    sourceSets.named("main") {
        kotlin.directories.add(runeDir.resolve("android/src/main/java").path)
        jniLibs.directories.add(staged.resolve("jniLibs").path)
        res.directories.add(staged.resolve("res").path)
        assets.directories.add(staged.resolve("assets").path)
    }
}

dependencies {
    implementation(libs.media3.exoplayer)
    implementation(libs.media3.session)
}
