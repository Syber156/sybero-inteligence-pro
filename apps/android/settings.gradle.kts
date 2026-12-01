// Sybero Inteligence Pro — Mobile Edition. Desenvolvido por Marcelo de Oliveira Lima
pluginManagement {
    repositories { google(); mavenCentral(); gradlePluginPortal() }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories { google(); mavenCentral() }
}
rootProject.name = "sybero-inteligence-pro"
include(":app")
