package app.globecraft.mobile

import android.app.LocaleManager
import android.content.res.Configuration
import android.content.res.Resources
import android.os.Build
import android.os.LocaleList
import java.util.Locale

/*
 * The app's language: the phone's own, or one chosen in Settings. Android 13 keeps the
 * choice itself (its App languages list shows it too); before that it is kept here and
 * laid over the activity as it starts.
 */

/** Each language by its own name; the same as the desktop's. */
private val LANGUAGES = listOf(
    "en" to "English", "pt-BR" to "Português (Brasil)", "de" to "Deutsch",
    "es" to "Español", "fr" to "Français", "ja" to "日本語",
)
private const val KEPT = "language"

/** Which of [LANGUAGES] is chosen; -1 for the phone's own. */
private fun MainActivity.chosenLanguage(): Int {
    val tag = if (Build.VERSION.SDK_INT >= 33) {
        getSystemService(LocaleManager::class.java).applicationLocales.takeIf { !it.isEmpty }?.get(0)?.language
    } else {
        prefs().getString(KEPT, null)?.substringBefore('-')
    } ?: return -1
    return LANGUAGES.indexOfFirst { (code, _) -> code.substringBefore('-') == tag }
}

internal fun MainActivity.languageName() = LANGUAGES.getOrNull(chosenLanguage())?.second ?: getString(R.string.language_phone)

internal fun MainActivity.languages() = Page(
    "language", getString(R.string.language),
    listOf(Line.Choice(listOf(getString(R.string.language_phone)) + LANGUAGES.map { it.second }, chosenLanguage() + 1) { n ->
        setLanguage(LANGUAGES.getOrNull(n - 1)?.first)
    }),
    back = ::showSettings,
)

/** The activity starts anew in the language, back in Settings. */
private fun MainActivity.setLanguage(code: String?) {
    showSettings()
    if (Build.VERSION.SDK_INT >= 33) {
        getSystemService(LocaleManager::class.java).applicationLocales =
            code?.let { LocaleList.forLanguageTags(it) } ?: LocaleList.getEmptyLocaleList()
        return
    }
    prefs().edit().putString(KEPT, code).apply()
    recreate()
}

/** Before Android 13: lays the kept choice over this activity's texts. */
internal fun MainActivity.speakChosenLanguage() {
    if (Build.VERSION.SDK_INT >= 33) return
    val chosen = prefs().getString(KEPT, null)?.let(Locale::forLanguageTag)
    // Names, dates and numbers go by the default; it outlives the activity.
    Locale.setDefault(chosen ?: Resources.getSystem().configuration.locales[0])
    chosen?.let { applyOverrideConfiguration(Configuration().apply { setLocale(it) }) }
}
