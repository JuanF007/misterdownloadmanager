package com.misterdownloadmanager.android

import android.app.Activity
import android.content.Context

/** What only one edition answers ([Platform.call]): the full edition updates itself. */
internal object EditionCalls {
    fun call(context: Context, activity: Activity?, what: String, a: String?): String? =
        SelfUpdate.call(context, activity, what, a)
}
