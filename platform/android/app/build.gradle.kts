plugins {
    id("com.android.application")
}

// The version of the Cargo workspace.
val cargoVersion = Regex("(?m)^version = \"(.+)\"")
    .find(rootDir.resolve("../../Cargo.toml").readText())!!.groupValues[1]

android {
    namespace = "io.github.izquierdojl.tolochaiptv"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.izquierdojl.tolochaiptv"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = cargoVersion
    }

    // The native libraries are built by scripts/build-apk.sh into src/main/jniLibs.
    packaging {
        jniLibs.useLegacyPackaging = false
    }
}
