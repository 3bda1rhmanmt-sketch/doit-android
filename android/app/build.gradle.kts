plugins { id("com.android.application") }

android {
    namespace = "app.doit"
    compileSdk = 35

    defaultConfig {
        applicationId = "app.doit"
        minSdk = 26
        targetSdk = 34
        versionCode = (System.getenv("GITHUB_RUN_NUMBER") ?: "1").toInt()
        versionName = "0.2.0"
    }
    // The build workflow provides this key; its passwords are Android's public debug defaults.
    signingConfigs.getByName("debug") { storeFile = rootProject.file("signing/doit.keystore") }
    buildTypes { release { signingConfig = signingConfigs.getByName("debug") } }
    packaging { jniLibs { useLegacyPackaging = true } }
}
