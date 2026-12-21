package dev.prismaemu.app

import android.app.Activity
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.drawable.Icon
import java.util.UUID

internal class WineShortcuts(private val activity: Activity) {
    private val launcher = activity.getSystemService(ShortcutManager::class.java)
    private val prefs = activity.getSharedPreferences("wine-launch", Activity.MODE_PRIVATE)

    private fun item(name: String, title: String, icon: Int): ShortcutInfo {
        val id = prefs.getString(name, null) ?: UUID.randomUUID().toString().also {
            prefs.edit().putString(name, it).apply()
        }
        return ShortcutInfo.Builder(activity, id)
            .setShortLabel(title.take(32))
            .setLongLabel(title)
            .setIcon(Icon.createWithResource(activity, icon))
            .setIntent(Intent(activity, WineActivity::class.java)
                .setAction(Intent.ACTION_VIEW).putExtra("shortcut", id)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP))
            .build()
    }

    private fun cmd() = item("terminal", "CMD", android.R.drawable.ic_menu_edit)
    private fun pixels() = item("pixels", "Prisma Pixels", android.R.drawable.ic_menu_gallery)

    fun publish() {
        val entries = listOf(cmd(), pixels())
        if (launcher.dynamicShortcuts.map { it.id }.toSet() != entries.map { it.id }.toSet()) {
            launcher.setDynamicShortcuts(entries)
        }
    }

    fun pin(target: String): Boolean {
        if (!launcher.isRequestPinShortcutSupported) return false
        val info = when (target) {
            "terminal" -> cmd()
            "pixels" -> pixels()
            else -> item(target, target.removePrefix("exe:").dropLast(4), android.R.drawable.ic_menu_view)
        }
        return launcher.requestPinShortcut(info, null)
    }

    fun target(intent: Intent): String? {
        if (intent.action != Intent.ACTION_VIEW) return null
        val id = intent.getStringExtra("shortcut") ?: return null
        return prefs.all.entries.singleOrNull { it.value == id }?.key
    }
}
