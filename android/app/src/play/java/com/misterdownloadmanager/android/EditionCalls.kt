package com.misterdownloadmanager.android

import android.app.Activity
import android.content.Context

/** What only one edition answers ([Platform.call]): nothing more in the Google Play edition. */
internal object EditionCalls {
    @Suppress("UNUSED_PARAMETER")
    fun call(context: Context, activity: Activity?, what: String, a: String?): String? = null
}
