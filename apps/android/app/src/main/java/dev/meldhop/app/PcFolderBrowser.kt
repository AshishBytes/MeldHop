package dev.meldhop.app

import android.app.Activity
import android.app.Dialog
import android.os.Build
import android.text.TextUtils
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.BaseAdapter
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.LinearLayout.LayoutParams
import android.widget.ListView
import android.widget.TextView
import android.widget.Toast
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONObject

/** One browsing session, with a separate query and list position for each level. */
internal class PcFolderBrowser(
    private val activity: Activity,
    private val engine: RelayEngine,
    private val theme: ColorScheme,
    private val cb: FilesCallbacks
) {
    private data class Level(val title: String, val id: String? = null, val writable: Boolean = false,
                             var query: String = "", var first: Int = 0, var top: Int = 0,
                             var sort: Int = 0, var filter: Int = 0)
    private val owner = engine.store
    private val stack = mutableListOf(Level(cb.peerDisplayName()))
    private val current get() = stack.last()
    private val root get() = stack.getOrNull(1)
    private val folderId get() = current.id.takeIf { stack.size > 2 }
    private val writable get() = root?.writable == true && engine.peerFeatures?.optBoolean("browse_write") == true
    private val dialog = Dialog(activity, if (theme.dark) android.R.style.Theme_DeviceDefault_NoActionBar
        else android.R.style.Theme_DeviceDefault_Light_NoActionBar)
    private val list = ListView(activity)
    private val title = label(Type.TitleMd)
    private val detail = label(Type.BodySm)
    private val status = label(Type.BodySm)
    private val empty = label(Type.BodyMd)
    private val up = UiKit.compactChip(activity, theme, "‹") { back() }
    private val sort = UiKit.compactChip(activity, theme, "Sort") { choose(true) }
    private val filter = UiKit.compactChip(activity, theme, "Filter") { choose(false) }
    private val create = UiKit.iconButton(activity, theme, AppIcon.PLUS, "New PC folder") { edit(null) }
    private val search = UiKit.inputField(activity, theme, "Search this folder", "") {
        current.query = it
        applyFilter(false)
    }
    private val sortNames = listOf("Name", "Size", "Newest")
    private val filters get() = if (root == null) listOf("All", "Starred") else listOf("All", "Folders", "Files")
    private var entries = emptyList<JSONObject>()
    private var shown = emptyList<JSONObject>()
    private var requestId = 0
    private var storage = ""
    private var loading = false
    private var failed = false
    private fun d(v: Int) = UiDraw.dp(activity, v)
    private fun weighted() = LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f)
    private fun label(style: Type) = TextView(activity).apply {
        role(style)
        setTextColor(if (style == Type.BodySm) theme.onSurfaceVariant else theme.onSurface)
        setSingleLine()
        ellipsize = TextUtils.TruncateAt.MIDDLE
    }
    private fun active() = dialog.isShowing && !activity.isFinishing && !activity.isDestroyed && owner === engine.store
    private fun message(text: String) = Toast.makeText(activity, text, Toast.LENGTH_SHORT).show()
    private fun favorite(node: JSONObject) = owner.getPref("pc_fav_" + node.getString("id")) == "true"
    private fun directory(node: JSONObject) = root == null || node.optBoolean("is_dir")

    fun show() {
        val page = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(theme.surface)
        }
        ViewCompat.setOnApplyWindowInsetsListener(page) { view, insets ->
            val safe = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
                or WindowInsetsCompat.Type.ime())
            view.setPadding(safe.left + d(16), safe.top + d(8), safe.right + d(16), safe.bottom)
            insets
        }
        fun row() = LinearLayout(activity).apply {
            gravity = Gravity.CENTER_VERTICAL
            page.addView(this, LayoutParams(-1, -2).apply { bottomMargin = d(8) })
        }
        row().apply {
            up.contentDescription = "Parent folder"
            addView(up, LayoutParams(d(48), -2).apply { rightMargin = d(8) })
            addView(LinearLayout(activity).apply {
                orientation = LinearLayout.VERTICAL
                addView(title)
                addView(detail)
            }, weighted())
            addView(UiKit.compactChip(activity, theme, "Close") { dialog.dismiss() })
        }
        search.setSingleLine()
        page.addView(search, LayoutParams(-1, -2).apply { bottomMargin = d(8) })
        row().apply {
            addView(sort, weighted().apply { rightMargin = d(8) })
            addView(filter, weighted())
            addView(create, LayoutParams(d(48), -2))
        }
        status.setPadding(0, 0, 0, d(8))
        page.addView(status)
        empty.isSingleLine = false
        empty.gravity = Gravity.CENTER
        empty.setOnClickListener { if (failed) load() }
        page.addView(empty, LayoutParams(-1, 0, 1f))
        list.emptyView = empty
        list.divider = android.graphics.drawable.ColorDrawable(theme.hairline)
        list.dividerHeight = 1
        list.adapter = adapter
        page.addView(list, LayoutParams(-1, 0, 1f))
        dialog.setContentView(page)
        dialog.window?.let {
            androidx.core.view.WindowCompat.setDecorFitsSystemWindows(it, false)
            // Older Android versions need resize for the IME inset callback.
            @Suppress("DEPRECATION")
            it.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN or
                WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
        }
        dialog.setOnKeyListener { _, key, event ->
            if (key != KeyEvent.KEYCODE_BACK) false else {
                if (event.action == KeyEvent.ACTION_UP) back()
                true
            }
        }
        dialog.show()
        if (Build.VERSION.SDK_INT >= 33) dialog.onBackInvokedDispatcher.registerOnBackInvokedCallback(0) { back() }
        load()
    }

    private fun remember() {
        current.first = list.firstVisiblePosition.coerceAtLeast(0)
        current.top = list.getChildAt(0)?.top ?: 0
    }

    private fun back() {
        if (stack.size == 1) dialog.dismiss() else {
            stack.removeAt(stack.lastIndex)
            load()
        }
    }

    private fun load() {
        if (!active()) return
        val request = ++requestId
        val parent = root
        loading = true
        failed = false
        storage = ""
        entries = emptyList()
        title.text = current.title
        detail.text = if (parent == null) "Shared PC folders" else stack.dropLast(1).joinToString("  /  ") { it.title }
        up.visibility = if (parent == null) View.GONE else View.VISIBLE
        create.visibility = if (writable) View.VISIBLE else View.GONE
        create.isEnabled = false
        search.setText(current.query)
        search.setSelection(search.length())
        applyFilter(false)
        val query = if (parent == null) JSONObject().put("kind", "ListRoots")
            else JSONObject().put("kind", "ListFolder").put("root_id", parent.id).put("folder_id", folderId ?: JSONObject.NULL)
        engine.requestPc(query) { result ->
            if (!active() || request != requestId) return@requestPc
            loading = false
            val obj = result.getOrNull()
            val data = obj?.optJSONArray(if (parent == null) "roots" else "entries")
            failed = data == null
            if (data != null) {
                entries = (0 until data.length()).map { data.getJSONObject(it) }
                val free = obj.optLong("free_bytes", -1L)
                if (free >= 0) storage = "  ·  ${engine.formatBytes(free)} free"
            }
            create.isEnabled = !failed
            applyFilter(true)
        }
    }

    private fun choose(bySort: Boolean) {
        val options = if (bySort) sortNames else filters
        UiDraw.themedAlertBuilder(activity, theme).setTitle(if (bySort) "Sort by" else "Show")
            .setSingleChoiceItems(options.toTypedArray(), if (bySort) current.sort else current.filter) { chooser, i ->
                if (bySort) current.sort = i else current.filter = i
                chooser.dismiss()
                applyFilter(false)
            }.show()
    }

    private fun applyFilter(restore: Boolean) {
        sort.text = "Sort · ${sortNames[current.sort]}"
        filter.text = "Show · ${filters[current.filter]}"
        val query = current.query.trim()
        shown = entries.filter { node ->
            node.getString("name").contains(query, true) && when (filters[current.filter]) {
                "Folders" -> directory(node)
                "Files" -> !directory(node)
                "Starred" -> favorite(node)
                else -> true
            }
        }.sortedWith(compareBy<JSONObject> { !directory(it) }.thenByDescending {
            when (current.sort) {
                1 -> it.optLong("size")
                2 -> it.optLong("modified_ms")
                else -> 0L
            }
        }.thenBy { it.getString("name").lowercase() })
        val mode = if (root == null) "" else if (writable) "  ·  Can edit" else "  ·  Read only"
        status.text = if (loading || failed) "" else "${shown.size} items$mode$storage"
        empty.text = when {
            loading -> "Opening folder…"
            failed -> "PC unavailable or access ended. Tap to retry."
            entries.isEmpty() && root == null -> "Choose Share PC folder in Files on your PC."
            entries.isEmpty() -> "This folder is empty."
            else -> "No matches. Try another name or filter."
        }
        adapter.notifyDataSetChanged()
        if (restore) list.setSelectionFromTop(current.first, current.top) else list.setSelection(0)
    }

    private inner class ItemRow : LinearLayout(activity) {
        val icon = ImageView(activity)
        val name = label(Type.LabelLg)
        val meta = label(Type.BodySm)
        val more = UiKit.compactChip(activity, theme, "…", bg = ColorScheme.clear, border = ColorScheme.clear) {}
        init {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = d(66)
            addView(icon, LayoutParams(d(38), d(38)).apply { rightMargin = d(12) })
            addView(LinearLayout(activity).apply {
                orientation = VERTICAL
                addView(name)
                addView(meta)
            }, weighted())
            addView(more, LayoutParams(d(48), d(48)))
        }
        fun bind(node: JSONObject) {
            val dir = directory(node)
            val raw = node.getString("name")
            name.text = raw
            meta.text = when {
                root == null -> if (node.optBoolean("writable")) "Shared folder · Can edit" else "Shared folder · Read only"
                dir -> "Folder"
                else -> raw.substringAfterLast('.', "File").take(9).uppercase() + "  ·  " + engine.formatBytes(node.optLong("size"))
            }
            icon.background = UiDraw.card(activity, theme.surfaceContainerHigh, null, Dimen.chip)
            icon.scaleType = ImageView.ScaleType.CENTER
            icon.setImageDrawable(VectorIconDrawable(if (dir) AppIcon.FOLDER else AppIcon.FILE, theme.primary, d(22)))
            more.text = if (root == null) { if (favorite(node)) "★" else "☆" } else if (writable) "…" else if (dir) "›" else "↓"
            more.contentDescription = when {
                root == null -> if (favorite(node)) "Unstar $raw" else "Star $raw"
                writable -> "Manage $raw"
                dir -> "Open $raw"
                else -> "Copy $raw"
            }
            setOnClickListener { open(node) }
            more.setOnClickListener {
                when {
                    root == null -> {
                        remember()
                        owner.setPref("pc_fav_" + node.getString("id"), (!favorite(node)).toString())
                        applyFilter(true)
                    }
                    writable -> UiDraw.themedAlertBuilder(activity, theme).setTitle(raw)
                        .setItems(arrayOf(if (dir) "Open" else "Copy to phone", "Rename", "Delete")) { _, i ->
                            when (i) { 0 -> open(node); 1 -> edit(node); 2 -> edit(node, true) }
                        }.show()
                    else -> open(node)
                }
            }
        }
    }

    private val adapter = object : BaseAdapter() {
        override fun getCount() = shown.size
        override fun getItem(position: Int) = shown[position]
        override fun getItemId(position: Int) = position.toLong()
        override fun getView(position: Int, convertView: View?, parent: ViewGroup): View =
            (convertView as? ItemRow ?: ItemRow()).apply { bind(shown[position]) }
    }

    private val copying = mutableSetOf<Pair<String, String>>()

    private fun open(node: JSONObject) {
        if (!active()) return
        val name = node.getString("name")
        val id = node.getString("id")
        val parent = root
        if (parent == null || directory(node)) {
            remember()
            stack.add(Level(name, id, node.optBoolean("writable")))
            load()
            return
        }
        UiDraw.themedAlertBuilder(activity, theme).setTitle("Copy to phone?")
            .setMessage("$name\n${engine.formatBytes(node.optLong("size"))} · Copy to Workspace")
            .setNeutralButton("Properties") { _, _ ->
                val modified = node.optLong("modified_ms")
                val details = buildString {
                    appendLine(name)
                    appendLine(engine.formatBytes(node.optLong("size")))
                    if (modified > 0) append(java.text.DateFormat.getDateTimeInstance().format(java.util.Date(modified)))
                }
                UiDraw.themedAlertBuilder(activity, theme).setTitle("File details")
                    .setMessage(details).setPositiveButton("Close", null).show()
            }
            .setNegativeButton("Cancel", null)
            .setPositiveButton("Copy") { _, _ ->
                if (!active()) return@setPositiveButton
                val key = parent.id!! to id
                if (!copying.add(key)) {
                    message("Already copying this file")
                    return@setPositiveButton
                }
                val dest = runCatching { owner.pullDestination(key.first, id, name) }.getOrElse {
                    copying.remove(key)
                    message("Cannot prepare a safe destination")
                    return@setPositiveButton
                }
                val pull = JSONObject().put("kind", "PullFileRange")
                    .put("root_id", parent.id).put("file_id", id).put("offset", 0L)
                engine.requestPc(pull, dest) { result ->
                    copying.remove(key)
                    if (engine.store !== owner) return@requestPc
                    result.onSuccess {
                        owner.insertInbox(name, engine.peerName, dest, "file", "received", it.getLong("size"), "delivered")
                        message("Saved to Workspace")
                        cb.requestReRender()
                    }.onFailure { message("Copy failed or permission revoked") }
                }
            }.show()
    }

    private fun edit(node: JSONObject?, delete: Boolean = false) {
        if (!active() || !writable) return
        val operation = when { delete -> "DeleteEntry"; node == null -> "CreateFolder"; else -> "RenameEntry" }
        val action = when { delete -> "Delete"; node == null -> "Create"; else -> "Rename" }
        val name = node?.getString("name").orEmpty()
        var replacement = name
        val builder = UiDraw.themedAlertBuilder(activity, theme)
        if (delete) builder.setTitle("Delete from PC?").setMessage("Permanently remove $name from this PC?")
        else builder.setTitle(if (node == null) "New PC folder" else "Rename")
            .setView(UiKit.inputField(activity, theme, "Name", name) { replacement = it })
        builder.setNegativeButton("Cancel", null).setPositiveButton(action) { _, _ ->
            if (!active() || !writable) return@setPositiveButton
            remember()
            val request = JSONObject().put("kind", operation).put("root_id", root?.id)
            if (node == null) request.put("folder_id", folderId ?: JSONObject.NULL).put("name", replacement)
            else request.put("entry_id", node.getString("id"))
            if (operation == "RenameEntry") request.put("new_name", replacement)
            engine.requestPc(request) {
                if (it.isFailure) message("Could not update this folder. Check access on the PC.")
                load()
            }
        }.show()
    }
}
