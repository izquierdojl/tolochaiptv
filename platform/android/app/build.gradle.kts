plugins {
    id("com.android.application")
}

// The version of the Cargo workspace.
val cargoVersion = Regex("(?m)^version = \"(.+)\"")
    .find(rootDir.resolve("../../Cargo.toml").readText())!!.groupValues[1]

// MAJOR*10000 + MINOR*100 + PATCH, so every published version is higher than the one before and
// Android accepts it as an update (a suffix like -rc1 does not count).
val versionCodeOfCargo = cargoVersion.substringBefore('-').split('.').map { it.toInt() }
    .let { (major, minor, patch) -> major * 10000 + minor * 100 + patch }

// The signing key comes from the environment, never from a file of the repository (research.md
// R-28). Without all four variables only the debug build is signed.
val signingVariables = listOf(
    "TOLOCHA_KEYSTORE", "TOLOCHA_KEYSTORE_PASSWORD", "TOLOCHA_KEY_ALIAS", "TOLOCHA_KEY_PASSWORD",
)
val canSignRelease = signingVariables.all { !System.getenv(it).isNullOrEmpty() }

android {
    namespace = "io.github.izquierdojl.tolochaiptv"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.izquierdojl.tolochaiptv"
        minSdk = 26
        targetSdk = 36
        versionCode = versionCodeOfCargo
        versionName = cargoVersion
    }

    signingConfigs {
        if (canSignRelease) {
            create("release") {
                storeFile = file(System.getenv("TOLOCHA_KEYSTORE"))
                storePassword = System.getenv("TOLOCHA_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("TOLOCHA_KEY_ALIAS")
                keyPassword = System.getenv("TOLOCHA_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isDebuggable = false
            // The native code is already optimised by Cargo; there is no Java to shrink.
            isMinifyEnabled = false
            if (canSignRelease) {
                signingConfig = signingConfigs.getByName("release")
            }
        }
    }

    // The native libraries are built by scripts/build-apk.sh into src/main/jniLibs.
    packaging {
        jniLibs.useLegacyPackaging = false
    }
}
