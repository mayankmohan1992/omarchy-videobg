import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Io
import Quickshell.Wayland
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// A small desktop control panel for the OWE video wallpaper. It lives on the
// background layer, so it is visible on the desktop and never covers windows.
Item {
  id: root

  property string omarchyPath: Quickshell.env("OMARCHY_PATH")
  property var shell: null
  property var manifest: null

  readonly property string home: Quickshell.env("HOME")
  readonly property string pluginId: root.manifest && root.manifest.id
    ? String(root.manifest.id) : "mayank.videobg"
  readonly property string pluginDir: root.manifest && root.manifest.__sourceDir
    ? String(root.manifest.__sourceDir)
    : root.home + "/.config/omarchy/plugins/" + root.pluginId
  readonly property string helper: root.pluginDir + "/bin/videobg"
  readonly property string youtubeHelper: root.pluginDir + "/bin/youtube"
  readonly property string streamHelper: root.pluginDir + "/bin/stream"
  readonly property string python: "/usr/bin/python3"
  readonly property string oweBin: "/usr/bin/owe"
  readonly property bool rtl: Commons.I18n.rightToLeft

  readonly property var defaultState: ({
    enabled: false,
    video: "",
    playlist: "all",
    previousBackground: "",
    muted: true,
    paused: false,
    loopPlaylist: true
  })

  property var appState: root.defaultState
  readonly property bool active: root.appState.enabled === true
  property bool stateLoaded: false
  property bool expanded: false
  readonly property bool opened: root.expanded
  property bool panelMapped: true
  property bool focusPrimed: false
  property real keepPickerFocusUntil: 0
  property string lastEngine: ""

  property string note: ""
  property bool noteIsError: false
  property string hoverHint: ""
  property string scanError: ""
  property bool scanning: false
  property bool scanAgain: false
  property bool scanLoaded: false
  property var playlists: []
  property string libraryDir: ""
  property string configPath: ""
  property bool autoAdvance: true
  property bool truncated: false
  property string browsePlaylistId: "all"

  // Local playlists come from videobg scan; YouTube playlists from the youtube
  // helper's saved yt-playlists.json.
  property var ytPlaylists: []
  property var history: []
  property bool historyLoaded: false
  property string searchText: ""
  property bool searching: false
  property string searchError: ""
  property var ytResults: []
  property var linkEntry: null
  property bool linkPending: false
  property string linkError: ""
  property string searchJobText: ""
  property string pendingSearchText: ""
  property string linkJobText: ""
  property string pendingLinkText: ""
  property int selectedRow: -1
  property bool loadingPlaylist: false
  property string playlistJobId: ""
  property string pendingPlaylistId: ""
  property var rememberJob: null
  property bool historyDone: false
  property bool ytPlaylistsDone: false
  property bool startupResumeChecked: false

  // Streaming session (mpvpaper + libmpv/yt-dlp).
  property bool streamActive: false
  property bool streamStarting: false
  property bool streamTransition: false
  property bool oweActive: false
  property var streamJob: null
  property var pendingLocalJob: null
  property string afterStillAction: ""
  property string afterBgAction: ""
  property string afterStopAction: ""
  property bool cancelStartForDisable: false
  property var streamAuxQueue: []
  property var pendingTouchJob: null
  property string lastStreamVideoId: ""
  property string lastStreamPath: ""
  property real lastStreamTimePos: -1
  property real streamIgnoreWrapUntil: 0
  property var streamPruneResult: null
  property var prefetchRequested: ({})
  property string hoverPrefetchId: ""
  property var startupInfo: null

  property bool busy: false
  property bool disabling: false
  property bool switching: false
  property bool applyFailed: false
  property bool pendingAutoPlay: false
  property var pendingPlay: null
  property var currentPlayJob: null
  property string pendingRequestedPath: ""
  property bool pendingEnableExpand: false
  property bool pendingEnableAfterLoad: false

  property bool uiPaused: false
  property int lastPauseCommandAt: 0
  property var lastStatus: ({})
  property string statusFailedPath: ""
  property string lastRenderPath: ""
  property real lastTimePos: -1
  property real ignoreWrapUntil: 0
  property real lastSwitchAt: 0
  property bool pendingReapply: false
  property real lastReapplyAt: 0
  property real startupAt: 0

  property var persistQueue: ({})
  property var muteJob: null
  property var muteNext: null
  property var pendingMuteRetry: null

  Commons.Translations {
    id: strings
    directory: Qt.resolvedUrl("i18n")
  }

  // -------------------------------------------------------------- theme tokens

  readonly property color foreground: Commons.Color.popups.text
  readonly property color background: Commons.Color.popups.background
  readonly property color borderColor: Commons.Color.popups.border
  readonly property var borderSpec: Border.surfaceSpec("popups", "border", root.borderColor, Math.max(1, Style.space(2)))
  readonly property color accent: Commons.Color.accent
  readonly property color selectedBg: Commons.Color.menu.selectedBackground
  readonly property color hoverBg: Util.alpha(root.foreground, 0.1)

  // --------------------------------------------------------- panel dimensions

  readonly property int cardWidth: Style.space(440)
  readonly property int pillWidth: Style.space(380)
  readonly property int pad: Style.space(12)
  readonly property int gap: Style.space(6)
  readonly property int smallGap: Style.space(2)
  readonly property int pillHeight: Style.space(40)
  readonly property int pillPad: Style.space(8)
  readonly property int pillIconWidth: Style.space(24)
  readonly property int iconButtonWidth: Style.space(26)
  readonly property int headerHeight: Style.space(26)
  readonly property int searchHeight: Style.space(32)
  readonly property int chipHeight: Style.space(24)
  readonly property int rowHeight: Style.space(44)
  readonly property int footerHeight: Style.space(18)
  readonly property int maxListHeight: root.rowHeight * 5 + root.smallGap * 4
  readonly property int pillTitleWidth: Math.max(Style.space(60),
    root.pillWidth - root.pillPad * 2 - root.pillIconWidth
      - root.iconButtonWidth * 5 - root.smallGap * 6)
  readonly property int edgeMargin: Style.space(16)

  readonly property string queryText: root.searchText.trim()

  readonly property int listHeight: {
    var count = root.visibleRows.length
    if (count === 0) return Style.space(96)
    return Math.min(root.maxListHeight, count * root.rowHeight + Math.max(0, count - 1) * root.smallGap)
  }
  readonly property bool chipsVisible: root.playlistList.length > 1 && root.queryText === ""
  readonly property int expandedHeight: root.pad * 2 + root.headerHeight + root.gap
    + root.searchHeight + root.gap
    + (root.chipsVisible ? root.chipHeight + root.gap : 0)
    + root.listHeight + root.gap + root.footerHeight
  readonly property int windowHeight: root.pad * 2 + root.headerHeight + root.gap
    + root.searchHeight + root.gap
    + root.chipHeight + root.gap + root.maxListHeight + root.gap + root.footerHeight
  readonly property bool emptyListVisible: root.queryText === "" && root.visibleRows.length === 0 && !root.scanning
  readonly property bool scanningListVisible: root.queryText === "" && root.visibleRows.length === 0 && root.scanning

  // ---------------------------------------------------------------- path helpers

  function videoExt(path) {
    return /\.(mp4|m4v|mov|webm|mkv|avi)$/i.test(String(path || ""))
  }

  function validPath(path) {
    var s = String(path || "")
    return s.length > 0 && s.length <= 4096 && s.charAt(0) === "/" && !/[\x00-\x1f]/.test(s)
  }

  function baseName(path) {
    var s = String(path || "")
    var i = s.lastIndexOf("/")
    return i >= 0 ? s.slice(i + 1) : s
  }

  function stemName(path) {
    var base = root.baseName(path)
    var dot = base.lastIndexOf(".")
    return dot > 0 ? base.slice(0, dot) : base
  }

  function samePath(a, b) {
    return String(a || "") === String(b || "")
  }

  // ------------------------------------------------------------- playlist model

  readonly property var localPlaylists: Array.isArray(root.playlists) ? root.playlists : []
  readonly property var savedYtPlaylists: Array.isArray(root.ytPlaylists) ? root.ytPlaylists : []
  readonly property var historyEntries: Array.isArray(root.history) ? root.history : []

  readonly property var historyVideos: {
    var out = []
    var list = root.historyEntries
    for (var i = 0; i < list.length; i++) {
      var e = list[i]
      if (!e || e.kind !== "video" || !e.videoId) continue
      out.push({
        path: String(e.path || ""),
        name: String(e.title || e.url || e.videoId),
        kind: "youtube",
        videoId: String(e.videoId),
        url: String(e.url || ""),
        channel: String(e.channel || ""),
        duration: String(e.duration || "")
      })
    }
    return out
  }

  readonly property var playlistList: {
    var source = root.localPlaylists.concat(root.savedYtPlaylists)
    var allList = []
    var rest = []
    var seen = ({})
    for (var i = 0; i < source.length; i++) {
      var pl = source[i]
      if (!pl || !pl.id || seen[pl.id]) continue
      seen[pl.id] = true
      if (String(pl.id) === "all") allList.push(pl)
      else rest.push(pl)
    }
    var out = []
    for (var a = 0; a < allList.length; a++) out.push(allList[a])
    if (root.historyEntries.length > 0) {
      out.push({
        id: "yt-history",
        name: "Recent links",
        kind: "youtube-history",
        videos: root.historyVideos
      })
    }
    return out.concat(rest)
  }

  function findPlaylist(id) {
    var list = root.playlistList
    for (var i = 0; i < list.length; i++) {
      if (list[i] && String(list[i].id) === String(id)) return list[i]
    }
    return null
  }

  readonly property var currentPlaylist: {
    var list = root.playlistList
    var wanted = root.findPlaylist(root.appState.playlist)
    if (wanted) return wanted
    var all = root.findPlaylist("all")
    if (all) return all
    return list.length > 0 ? list[0] : ({ id: "all", name: "All videos", videos: [] })
  }

  readonly property var currentVideos: {
    var pl = root.currentPlaylist
    return pl && Array.isArray(pl.videos) ? pl.videos : []
  }

  readonly property var browsePlaylist: {
    var list = root.playlistList
    for (var i = 0; i < list.length; i++) {
      if (list[i] && String(list[i].id) === String(root.browsePlaylistId)) return list[i]
    }
    for (var j = 0; j < list.length; j++) {
      if (list[j] && String(list[j].id) === "all") return list[j]
    }
    return list.length > 0 ? list[0] : ({ id: "all", name: "All videos", videos: [] })
  }

  readonly property var browseVideos: {
    var pl = root.browsePlaylist
    return pl && Array.isArray(pl.videos) ? pl.videos : []
  }

  function playlistDisplayName(pl) {
    if (!pl) return ""
    if (String(pl.id) === "all") return strings.t("playlist.all")
    if (String(pl.id) === "yt-history") return strings.t("playlist.recentLinks")
    return String(pl.name || "")
  }

  function videoForPath(path) {
    var list = root.playlistList
    for (var i = 0; i < list.length; i++) {
      var vids = list[i] && Array.isArray(list[i].videos) ? list[i].videos : []
      for (var j = 0; j < vids.length; j++) {
        if (vids[j] && root.samePath(vids[j].path, path)) return vids[j]
      }
    }
    return null
  }

  function playlistContains(pl, path) {
    if (!pl || !Array.isArray(pl.videos)) return false
    for (var i = 0; i < pl.videos.length; i++) {
      if (pl.videos[i] && root.samePath(pl.videos[i].path, path)) return true
    }
    return false
  }

  function playlistForVideoPath(path) {
    var current = root.findPlaylist(root.appState.playlist)
    if (current && String(current.id) !== "all" && root.playlistContains(current, path)) {
      return String(current.id)
    }
    var list = root.playlistList
    for (var i = 0; i < list.length; i++) {
      if (String(list[i].id) !== "all" && root.playlistContains(list[i], path)) return String(list[i].id)
    }
    if (current && root.playlistContains(current, path)) return String(current.id)
    return "all"
  }

  function parsePlaylistId(token) {
    var s = String(token || "").trim()
    if (s.indexOf("ytpl:") === 0) s = s.slice(5)
    if (/^[A-Za-z0-9_-]{10,128}$/.test(s)) return s
    var match = s.match(/[?&]list=([A-Za-z0-9_-]{10,128})/)
    if (match) return match[1]
    return ""
  }

  function lookupPlaylist(id) {
    var wanted = String(id || "")
    if (wanted.indexOf("ytpl:") !== 0 && wanted !== "yt-history" && wanted !== "all") wanted = "ytpl:" + wanted
    var list = root.playlistList
    for (var i = 0; i < list.length; i++) {
      if (list[i] && String(list[i].id) === wanted) return list[i]
    }
    return null
  }

  readonly property var currentVideoInfo: root.videoForPath(String(root.appState.video || ""))
  readonly property bool currentIsStream: !!(root.currentVideoInfo && root.currentVideoInfo.videoId)

  readonly property string currentTitle: {
    var path = String(root.appState.video || "")
    if (!path) return strings.t("panel.choose")
    var video = root.videoForPath(path)
    return video && video.name ? String(video.name) : root.stemName(path)
  }

  readonly property string pillTitle: root.streamStarting
    ? strings.t("status.startingStream")
    : root.currentTitle

  readonly property bool needsAdvance: root.autoAdvance && root.currentVideos.length > 1

  // ------------------------------------------------------------- search & rows

  function looksLikeYouTubeUrl(text) {
    var s = String(text || "").trim()
    if (!s) return false
    // A pasted link may arrive inside share text ("watch this: https://...").
    return /(?:(?:https?:\/\/)?(?:www\.|m\.|music\.)?(?:youtu\.be\/[A-Za-z0-9_-]{11}|(?:youtube\.com|youtube-nocookie\.com)\/(?:watch\?[^\s]*v=[A-Za-z0-9_-]{11}|shorts\/[A-Za-z0-9_-]{11}|live\/[A-Za-z0-9_-]{11}|embed\/[A-Za-z0-9_-]{11}|v\/[A-Za-z0-9_-]{11}|playlist\?[^\s]*list=[A-Za-z0-9_-]{10,128})))/i.test(s)
  }

  function parseJson(raw) {
    try {
      var value = JSON.parse(String(raw || "{}"))
      return value && typeof value === "object" ? value : null
    } catch (e) {
      return null
    }
  }

  function updateHistory(list) {
    root.history = Array.isArray(list) ? list : []
    if (root.browsePlaylistId === "yt-history" && root.history.length === 0) root.browsePlaylistId = "all"
  }

  readonly property var historyMatches: {
    var q = root.queryText.toLowerCase()
    if (!q) return []
    var list = root.historyEntries
    var out = []
    for (var i = 0; i < list.length; i++) {
      var e = list[i]
      if (!e) continue
      var hay = (String(e.title || "") + " " + String(e.url || "") + " "
        + String(e.channel || "") + " " + String(e.videoId || "") + " "
        + String(e.playlistId || "")).toLowerCase()
      if (hay.indexOf(q) !== -1) out.push(e)
      if (out.length >= 6) break
    }
    return out
  }

  readonly property var visibleRows: {
    var q = String(root.queryText || "")
    var rows = []
    if (q !== "") {
      if (root.looksLikeYouTubeUrl(q)) {
        rows.push({
          rowKind: "link",
          url: q,
          entry: root.linkEntry,
          pending: root.linkPending || !root.linkEntry,
          error: root.linkError
        })
        return rows
      }
      var matches = root.historyMatches
      for (var h = 0; h < matches.length; h++) rows.push({ rowKind: "history", entry: matches[h] })
      if (root.searching) rows.push({ rowKind: "status", text: strings.t("status.searchingYouTube") })
      var results = Array.isArray(root.ytResults) ? root.ytResults : []
      for (var r = 0; r < results.length; r++) rows.push({ rowKind: "search", result: results[r] })
      if (root.searchError !== "" && matches.length === 0 && results.length === 0 && !root.searching) {
        rows.push({ rowKind: "status", text: root.searchError, error: true })
      }
      if (!root.searching && root.searchError === "" && results.length === 0 && matches.length === 0) {
        rows.push({ rowKind: "status", text: strings.t("status.noResults") })
      }
      return rows
    }
    if (root.browsePlaylistId === "yt-history") {
      var hist = root.historyEntries
      for (var i = 0; i < hist.length; i++) rows.push({ rowKind: "history", entry: hist[i] })
      return rows
    }
    var vids = root.browseVideos
    for (var j = 0; j < vids.length; j++) rows.push({ rowKind: "entry", entry: vids[j] })
    return rows
  }

  readonly property int visibleRowCount: root.visibleRows.length

  function rowTitle(row) {
    if (!row) return ""
    if (row.rowKind === "entry") return String(row.entry.name || "")
    if (row.rowKind === "history") return String(row.entry.title || row.entry.url || "")
    if (row.rowKind === "link") {
      if (row.entry) return String(row.entry.title || row.entry.url || "")
      if (row.pending) return strings.t("status.resolvingLink")
      return String(row.url || "")
    }
    if (row.rowKind === "search") return String(row.result.title || "")
    return String(row.text || "")
  }

  function rowSubtitle(row) {
    if (!row) return ""
    if (row.rowKind === "entry") {
      var entry = row.entry
      if (entry && entry.kind === "youtube") {
        var bits = []
        if (entry.channel) bits.push(String(entry.channel))
        if (entry.duration) bits.push(String(entry.duration))
        return bits.join(" · ")
      }
      return ""
    }
    if (row.rowKind === "history") {
      var h = row.entry
      var parts = [h.kind === "playlist" ? strings.t("label.playlist") : strings.t("label.youtubeVideo")]
      if (h.channel) parts.push(String(h.channel))
      if (h.duration) parts.push(String(h.duration))
      return parts.join(" · ")
    }
    if (row.rowKind === "link") {
      if (row.pending) return String(row.url || "")
      if (!row.entry) return row.error ? strings.t("status.linkError") : String(row.url || "")
      var l = row.entry
      var linkParts = [l.kind === "playlist" ? strings.t("label.playlistLink") : strings.t("label.videoLink")]
      if (l.channel) linkParts.push(String(l.channel))
      if (l.kind === "playlist") linkParts.push(String(l.url || ""))
      return linkParts.join(" · ")
    }
    if (row.rowKind === "search") {
      var r = row.result
      var sub = []
      if (r.channel) sub.push(String(r.channel))
      if (r.duration) sub.push(String(r.duration))
      if (r.views) sub.push(String(r.views))
      return sub.join(" · ")
    }
    return ""
  }

  function rowGlyph(row) {
    if (!row) return ""
    if (row.rowKind === "entry") {
      if (root.samePath(String(row.entry.path || ""), String(root.appState.video || ""))) return "󰐊"
      if (row.entry.kind === "youtube") return "󰗃"
      return ""
    }
    if (row.rowKind === "history") {
      if (row.entry.kind === "playlist") return "󰐑"
      if (root.samePath(String(row.entry.path || ""), String(root.appState.video || ""))) return "󰐊"
      return "󰗃"
    }
    if (row.rowKind === "link") {
      return row.entry && row.entry.kind === "playlist" ? "󰐑" : "󰌷"
    }
    if (row.rowKind === "search") return "󰗃"
    return ""
  }

  function rowAccent(row) {
    if (!row) return false
    if (row.rowKind === "entry") {
      return root.samePath(String(row.entry.path || ""), String(root.appState.video || ""))
    }
    if (row.rowKind === "history" && row.entry.kind === "video") {
      return root.samePath(String(row.entry.path || ""), String(root.appState.video || ""))
    }
    if (row.rowKind === "link" && row.entry && row.entry.kind === "video") {
      return root.samePath(String(row.entry.path || ""), String(root.appState.video || ""))
    }
    return false
  }

  function rowActionable(row) {
    if (!row) return false
    if (row.rowKind === "status") return false
    if (row.rowKind === "link") return !!row.entry && !row.pending
    return true
  }

  readonly property string footerText: {
    if (root.streamStarting) return strings.t("status.startingStream")
    if (root.note !== "") return root.note
    if (root.hoverHint !== "") return root.hoverHint
    if (root.loadingPlaylist) return strings.t("status.loadingPlaylist")
    if (root.queryText !== "") {
      if (root.looksLikeYouTubeUrl(root.queryText)) {
        if (root.linkPending) return strings.t("status.resolvingLink")
        if (root.linkError !== "") return root.linkError
        if (root.linkEntry) return strings.t("status.linkReady")
        return ""
      }
      if (root.searching) return strings.t("status.searchingYouTube")
      if (root.searchError !== "") return root.searchError
      return strings.t("status.resultsHint").arg(Commons.I18n.formatNumber(root.visibleRowCount))
    }
    if (root.scanning) return strings.t("status.scanning")
    if (root.scanError !== "") return root.scanError
    if (root.truncated) return strings.t("status.truncated")
    if (root.browsePlaylistId === "yt-history") {
      var hc = root.historyEntries.length
      if (hc === 0) return strings.t("status.emptyLinksHint")
      return strings.tn("status.linksHint", hc).arg(Commons.I18n.formatNumber(hc))
    }
    var count = root.browseVideos.length
    if (count === 0) return strings.t("status.emptyHint")
    return strings.tn("status.videosHint", count).arg(Commons.I18n.formatNumber(count))
  }

  function noteHover(text, hovered) {
    if (hovered) root.hoverHint = text
    else if (root.hoverHint === text) root.hoverHint = ""
  }

  // --------------------------------------------------------- search & links

  function resetSearchState() {
    inputTimer.stop()
    root.searchText = ""
    root.searching = false
    root.searchError = ""
    root.ytResults = []
    root.linkEntry = null
    root.linkPending = false
    root.linkError = ""
    root.pendingSearchText = ""
    root.pendingLinkText = ""
    root.selectedRow = -1
    if (searchField.text !== "") searchField.text = ""
  }

  function onSearchTextChanged() {
    inputTimer.stop()
    root.searching = false
    root.searchError = ""
    root.ytResults = []
    root.linkEntry = null
    root.linkPending = false
    root.linkError = ""
    root.pendingSearchText = ""
    root.pendingLinkText = ""
    root.selectedRow = -1
    root.note = ""
    root.noteIsError = false
    var text = root.queryText
    if (text === "") return
    if (root.looksLikeYouTubeUrl(text)) {
      root.linkPending = true
    } else {
      root.searching = true
    }
    inputTimer.restart()
  }

  function handleInputTimer() {
    var text = root.queryText
    if (text === "") return
    if (root.looksLikeYouTubeUrl(text)) root.resolveLinkNow()
    else root.searchNow()
  }

  function clearSearch() {
    root.resetSearchState()
    root.note = ""
    root.noteIsError = false
  }

  function pasteClipboard() {
    if (pasteProc.running) return
    pasteProc.running = true
  }

  function resolveLinkNow() {
    var text = root.queryText
    if (!root.looksLikeYouTubeUrl(text)) return
    if (linkProc.running) {
      root.pendingLinkText = text
      root.linkPending = true
      return
    }
    root.linkJobText = text
    root.linkPending = true
    root.linkEntry = null
    root.linkError = ""
    linkProc.command = [root.youtubeHelper, "link", text]
    linkProc.running = true
  }

  function searchNow() {
    var text = root.queryText
    if (text === "" || root.looksLikeYouTubeUrl(text)) return
    if (searchProc.running) {
      root.pendingSearchText = text
      root.searching = true
      return
    }
    root.startSearch(text)
  }

  function startSearch(text) {
    root.searchJobText = text
    root.searching = true
    root.searchError = ""
    searchProc.command = [root.youtubeHelper, "search", text]
    searchProc.running = true
  }

  function mergeYtPlaylist(playlist) {
    if (!playlist || !playlist.id) return
    var list = Array.isArray(root.ytPlaylists) ? root.ytPlaylists.slice() : []
    var found = false
    for (var i = 0; i < list.length; i++) {
      if (list[i] && String(list[i].id) === String(playlist.id)) {
        list[i] = playlist
        found = true
        break
      }
    }
    if (!found) list.unshift(playlist)
    root.ytPlaylists = list
  }

  function openYouTubePlaylist(token) {
    var pid = root.parsePlaylistId(token)
    if (!pid) {
      root.note = strings.t("status.playlistError")
      root.noteIsError = true
      return
    }
    var id = "ytpl:" + pid
    var existing = root.findPlaylist(id)
    if (existing) {
      root.resetSearchState()
      root.browsePlaylistId = id
      root.expanded = true
      root.hoverHint = ""
      root.note = ""
      root.noteIsError = false
      Qt.callLater(function() { root.prefetchVisibleRows() })
      return
    }
    if (playlistProc.running) {
      root.pendingPlaylistId = pid
      return
    }
    root.startPlaylistLoad(pid)
  }

  function startPlaylistLoad(pid) {
    root.loadingPlaylist = true
    root.playlistJobId = pid
    root.note = ""
    root.noteIsError = false
    playlistProc.command = [root.youtubeHelper, "playlist", pid]
    playlistProc.running = true
  }

  function rememberAndPlay(result) {
    if (!result || !result.videoId) return
    if (rememberProc.running || root.streamStarting || root.streamTransition) return
    root.rememberJob = result
    rememberProc.command = [
      root.youtubeHelper, "remember",
      String(result.videoId), String(result.title || ""),
      String(result.channel || ""), String(result.duration || "")
    ]
    rememberProc.running = true
  }

  function removeHistoryEntry(id) {
    if (!id || removeProc.running) return
    removeProc.command = [root.youtubeHelper, "remove", String(id)]
    removeProc.running = true
  }

  function firstActionableIndex() {
    var rows = root.visibleRows || []
    for (var i = 0; i < rows.length; i++) {
      if (root.rowActionable(rows[i])) return i
    }
    return -1
  }

  function moveSelection(delta) {
    var rows = root.visibleRows || []
    if (rows.length === 0) return
    var start = root.selectedRow
    for (var step = 1; step <= rows.length; step++) {
      var next
      if (start < 0) next = delta > 0 ? step - 1 : rows.length - step
      else next = ((start + delta * step) % rows.length + rows.length) % rows.length
      if (next >= 0 && next < rows.length && root.rowActionable(rows[next])) {
        root.selectedRow = next
        resultList.positionViewAtIndex(next, ListView.Contain)
        root.prefetchOnHover(root.rowVideoId(rows[next]))
        return
      }
    }
  }

  function activateSelectedRow() {
    if (root.streamStarting || root.streamTransition) return
    var rows = root.visibleRows || []
    var idx = root.selectedRow
    if (idx >= 0 && idx < rows.length && root.rowActionable(rows[idx])) {
      root.activateRow(idx)
      return
    }
    idx = root.firstActionableIndex()
    if (idx >= 0) {
      root.selectedRow = idx
      root.activateRow(idx)
      return
    }
    if (root.queryText !== "") {
      if (root.looksLikeYouTubeUrl(root.queryText)) root.resolveLinkNow()
      else root.searchNow()
    }
  }

  function activateRow(index) {
    if (root.streamStarting || root.streamTransition) return
    var rows = root.visibleRows || []
    if (index < 0 || index >= rows.length) return
    var row = rows[index]
    if (!root.rowActionable(row)) return
    root.note = ""
    root.noteIsError = false
    if (row.rowKind === "entry") {
      root.playVideo(String(row.entry.path || ""), String(root.browsePlaylistId),
        { fromPicker: true, info: row.entry })
    } else if (row.rowKind === "history") {
      if (row.entry.kind === "playlist") root.openYouTubePlaylist(row.entry.url || row.entry.playlistId)
      else root.playVideo(String(row.entry.path || ""), "yt-history",
        { fromPicker: true, info: row.entry })
    } else if (row.rowKind === "link") {
      if (!row.entry) return
      if (row.entry.kind === "playlist") root.openYouTubePlaylist(row.entry.url || row.entry.playlistId)
      else root.playVideo(String(row.entry.path || ""), "yt-history",
        { fromPicker: true, info: row.entry })
    } else if (row.rowKind === "search") {
      root.rememberAndPlay(row.result)
    }
  }

  // ------------------------------------------------------------- state handling

  function setAppState(patch, persist) {
    root.appState = Object.assign({}, root.defaultState, root.appState, patch)
    if (persist !== false) root.persistState(patch)
  }

  function persistState(patch) {
    var next = ({})
    for (var k in root.persistQueue) next[k] = root.persistQueue[k]
    for (var key in patch) next[key] = patch[key]
    root.persistQueue = next
    root.runPersistQueue()
  }

  function runPersistQueue() {
    if (persistProc.running) return
    var keys = Object.keys(root.persistQueue || {})
    if (keys.length === 0) return
    var patch = root.persistQueue
    root.persistQueue = ({})
    var cmd = [root.helper, "set"]
    for (var i = 0; i < keys.length; i++) {
      var key = keys[i]
      var value = patch[key]
      cmd.push(key)
      cmd.push(typeof value === "boolean" ? (value ? "true" : "false") : String(value))
    }
    persistProc.command = cmd
    persistProc.running = true
  }

  function afterStateLoaded() {
    root.uiPaused = root.appState.paused === true
    if (!root.historyLoaded) {
      root.historyLoaded = true
      if (!historyProc.running) historyProc.running = true
      if (!ytPlaylistsProc.running) ytPlaylistsProc.running = true
    }
    if (root.appState.enabled) {
      root.startupAt = Date.now()
      root.panelMapped = true
      root.lastEngine = ""
      root.rescan()
      root.tryResumeStartup()
    }
    root.runPrune()
    if (root.pendingEnableAfterLoad) {
      root.pendingEnableAfterLoad = false
      root.expanded = root.pendingEnableExpand
      root.enableFeature(root.pendingRequestedPath, root.pendingEnableExpand)
    }
  }

  function handleStartupStreamStatus(raw) {
    var st = root.parseJson(raw)
    var info = root.startupInfo
    root.startupInfo = null
    if (!info || !root.appState.enabled) return
    if (st && st.ok && st.running && st.ipc && String(st.videoId || "") === String(info.videoId || "")) {
      root.streamStarting = false
      root.streamActive = true
      root.streamTransition = false
      root.oweActive = false
      root.lastStreamVideoId = ""
      root.lastStreamPath = ""
      root.lastStreamTimePos = -1
      root.uiPaused = st.paused === true
      root.lastPauseCommandAt = Date.now()
      root.queueStreamAux(["mute", root.appState.muted ? "1" : "0"])
      root.queueStreamAux(["pause", root.appState.paused ? "1" : "0"])
      root.prefetchNextAfter(info.videoId)
      root.requestBgSuspended(true, "adoptStream")
      root.pollTick()
      return
    }
    root.playVideo(root.appState.video, root.appState.playlist, {
      preservePaused: root.appState.paused === true,
      startup: true,
      info: info
    })
  }

  function tryResumeStartup() {
    if (root.startupResumeChecked || !root.stateLoaded) return
    if (!root.appState.enabled || !root.appState.video) {
      root.startupResumeChecked = true
      return
    }
    if (!root.historyDone || !root.ytPlaylistsDone) return
    root.startupResumeChecked = true
    var info = root.videoForPath(root.appState.video)
    if (info && info.videoId) {
      root.startupInfo = info
      startupStreamProc.running = true
    } else {
      root.oweActive = true
      root.pollTick()
      root.startSettlePolls()
      if (root.appState.paused) Quickshell.execDetached([root.oweBin, "pause"])
      if (root.appState.muted) root.requestMute(true, 3)
    }
  }

  function enableFeature(playPath, expand) {
    root.pendingRequestedPath = typeof playPath === "string" ? playPath : ""
    root.pendingEnableExpand = expand === true
    if (!root.stateLoaded) {
      root.pendingEnableAfterLoad = true
      return
    }
    if (root.appState.enabled) {
      if (root.pendingEnableExpand) root.openPicker()
      if (root.pendingRequestedPath !== "" && root.validPath(root.pendingRequestedPath)
          && root.videoExt(root.pendingRequestedPath)) {
        root.playVideo(root.pendingRequestedPath, root.playlistForVideoPath(root.pendingRequestedPath), {})
      }
      root.pendingRequestedPath = ""
      return
    }
    if (root.busy) return
    root.busy = true
    root.note = ""
    root.noteIsError = false
    savePrevProc.running = true
  }

  function finishEnable(previousBackground) {
    var prev = String(previousBackground || "")
    if (!prev) prev = String(root.appState.previousBackground || "")
    // Set expanded before the panel becomes visible so the layer surface is
    // created directly on the Top layer (a pending picker from `show`).
    root.expanded = root.pendingEnableExpand
    root.setAppState({ enabled: true, previousBackground: prev, paused: false }, true)
    root.uiPaused = false
    root.busy = false
    root.startupAt = 0
    root.panelMapped = true
    root.lastEngine = ""
    root.rescan()
    var wanted = root.pendingRequestedPath
    root.pendingRequestedPath = ""
    if (wanted !== "" && root.validPath(wanted) && root.videoExt(wanted)) {
      root.playVideo(wanted, root.playlistForVideoPath(wanted), { expand: root.pendingEnableExpand })
    } else if (root.appState.video && root.validPath(root.appState.video) && root.videoExt(root.appState.video)) {
      root.playVideo(root.appState.video, root.appState.playlist, {})
    } else if (root.pendingEnableExpand) {
      root.pendingAutoPlay = false
      root.expanded = true
    } else {
      root.pendingAutoPlay = true
      root.maybeAutoPlay()
    }
  }

  function maybeAutoPlay() {
    if (!root.appState.enabled || !root.pendingAutoPlay) return
    if (root.scanning || !root.scanLoaded) return
    if (root.appState.video && root.videoExt(root.appState.video)) {
      root.pendingAutoPlay = false
      return
    }
    var pl = root.findPlaylist(root.appState.playlist)
    if (pl && Array.isArray(pl.videos) && pl.videos.length > 0) {
      root.pendingAutoPlay = false
      root.playVideo(pl.videos[0].path, String(pl.id), {})
      return
    }
    var list = root.playlistList
    for (var i = 0; i < list.length; i++) {
      if (list[i] && Array.isArray(list[i].videos) && list[i].videos.length > 0) {
        root.pendingAutoPlay = false
        root.playVideo(list[i].videos[0].path, String(list[i].id), {})
        return
      }
    }
    root.pendingAutoPlay = false
    root.expanded = true
  }

  function disableFeature() {
    if (!root.stateLoaded || root.busy || root.disabling) return
    if (!root.appState.enabled) return
    root.busy = true
    root.disabling = true
    root.note = ""
    root.noteIsError = false
    if (playlistProc.running) playlistProc.running = false
    root.loadingPlaylist = false
    root.pendingPlaylistId = ""
    root.pendingLocalJob = null
    root.streamTransition = false
    if (root.streamStarting) {
      root.cancelStartForDisable = true
      if (streamStartProc.running || stillProc.running || bgSuspendProc.running) return
      root.streamStarting = false
      root.streamJob = null
      root.afterStillAction = ""
      root.afterBgAction = ""
    }
    if (root.streamActive || streamStopProc.running) {
      root.afterStopAction = "restore"
      if (!streamStopProc.running) streamStopProc.running = true
      return
    }
    root.runRestore()
  }

  function openPicker() {
    if (!root.appState.enabled) {
      root.enableFeature("", true)
      return
    }
    root.resetSearchState()
    root.browsePlaylistId = String(root.currentPlaylist.id || "all")
    if (!historyProc.running) historyProc.running = true
    if (!ytPlaylistsProc.running) ytPlaylistsProc.running = true
    root.rescan()
    root.expanded = true
    Qt.callLater(function() { root.prefetchVisibleRows() })
  }

  function collapsePicker() {
    root.expanded = false
    root.hoverHint = ""
    root.resetSearchState()
  }

  function openLibrary() {
    if (root.libraryDir !== "") Quickshell.execDetached(["/usr/bin/xdg-open", root.libraryDir])
  }

  // ------------------------------------------------------ stream lifecycle

  function queueStreamAux(args) {
    var q = Array.isArray(root.streamAuxQueue) ? root.streamAuxQueue.slice() : []
    q.push(args)
    root.streamAuxQueue = q
    root.runStreamAuxQueue()
  }

  function runStreamAuxQueue() {
    if (streamAuxProc.running) return
    var q = Array.isArray(root.streamAuxQueue) ? root.streamAuxQueue : []
    if (q.length === 0) return
    var next = q[0]
    root.streamAuxQueue = q.slice(1)
    streamAuxProc.command = [root.streamHelper].concat(next)
    streamAuxProc.running = true
  }

  function touchHistory(info) {
    if (!info || !info.videoId) return
    var cmd = [root.youtubeHelper, "touch", String(info.videoId),
      String(info.name || info.title || ""), String(info.channel || ""), String(info.duration || "")]
    if (touchProc.running) {
      root.pendingTouchJob = cmd
      return
    }
    root.startTouchJob(cmd)
  }

  function startTouchJob(cmd) {
    touchProc.command = cmd
    touchProc.running = true
  }

  function runPrune() {
    if (!root.stateLoaded || pruneProc.running) return
    pruneProc.running = true
  }

  function forgetPrefetch(videoId) {
    var vid = String(videoId || "")
    if (!vid || !root.prefetchRequested || !root.prefetchRequested[vid]) return
    var next = Object.assign({}, root.prefetchRequested)
    delete next[vid]
    root.prefetchRequested = next
  }

  function prefetchVideo(videoId) {
    root.prefetchVideos([String(videoId || "")])
  }

  function prefetchVideos(videoIds) {
    if (!videoIds || !videoIds.length) return
    var now = Date.now()
    var ttl = 30 * 60 * 1000
    var old = root.prefetchRequested || ({})
    var requested = ({})
    var keys = Object.keys(old)
    for (var k = 0; k < keys.length; k++) {
      var stamp = Number(old[keys[k]])
      if (!isFinite(stamp)) stamp = now
      if (now - stamp < ttl) requested[keys[k]] = stamp
    }
    if (Object.keys(requested).length > 200) requested = ({})
    var fresh = []
    for (var i = 0; i < videoIds.length; i++) {
      var vid = String(videoIds[i] || "")
      if (!/^[A-Za-z0-9_-]{11}$/.test(vid)) continue
      if (requested[vid] && now - Number(requested[vid]) < ttl) continue
      requested[vid] = now
      fresh.push(vid)
      if (fresh.length >= 5) break
    }
    if (fresh.length === 0) return
    root.prefetchRequested = requested
    Quickshell.execDetached([root.streamHelper, "prefetch"].concat(fresh))
  }

  function prefetchOnHover(videoId) {
    var vid = String(videoId || "")
    if (!vid) return
    root.hoverPrefetchId = vid
    hoverPrefetchTimer.restart()
  }

  function rowVideoId(row) {
    if (!row) return ""
    if (row.rowKind === "entry" || row.rowKind === "history" || row.rowKind === "link") {
      var entry = row.entry
      return entry && entry.videoId ? String(entry.videoId) : ""
    }
    if (row.rowKind === "search") {
      return row.result && row.result.videoId ? String(row.result.videoId) : ""
    }
    return ""
  }

  function prefetchVisibleRows() {
    var rows = root.visibleRows || []
    var ids = []
    for (var i = 0; i < rows.length && ids.length < 5; i++) {
      if (!root.rowActionable(rows[i])) continue
      var vid = root.rowVideoId(rows[i])
      if (vid) ids.push(vid)
    }
    if (ids.length > 0) root.prefetchVideos(ids)
  }

  function forgetYoutubePlaylist(playlist) {
    if (!playlist || forgetPlaylistProc.running) return
    var id = String(playlist.id || playlist.playlistId || "")
    if (id === "") return
    forgetPlaylistProc.command = [root.youtubeHelper, "forget-playlist", id]
    forgetPlaylistProc.running = true
  }

  function prefetchNextAfter(videoId) {
    var vids = root.currentVideos
    if (!vids || vids.length <= 1) return
    var index = -1
    for (var i = 0; i < vids.length; i++) {
      if (vids[i] && String(vids[i].videoId || "") === String(videoId || "")) { index = i; break }
    }
    if (index < 0) return
    var next = index + 1
    if (next >= vids.length) {
      if (!root.appState.loopPlaylist) next = -1
      else next = 0
    }
    if (next >= 0 && vids[next] && vids[next].videoId) root.prefetchVideo(vids[next].videoId)
    var prev = index - 1
    if (prev < 0) {
      if (!root.appState.loopPlaylist) prev = -1
      else prev = vids.length - 1
    }
    if (prev >= 0 && vids[prev] && vids[prev].videoId) root.prefetchVideo(vids[prev].videoId)
  }

  function requestBgSuspended(suspended, action) {
    root.afterBgAction = action
    bgSuspendProc.command = ["/usr/bin/omarchy-shell", "background", "setSuspended", suspended ? "true" : "false"]
    bgSuspendProc.running = true
  }

  function handleBgSuspendDone() {
    var action = root.afterBgAction
    root.afterBgAction = ""
    if (action === "startStream") {
      if (root.disabling) {
        root.requestBgSuspended(false, "restore")
        return
      }
      root.startStreamHelper()
    } else if (action === "playLocal") {
      if (root.disabling) root.runRestore()
      else root.finalizeLocalPlay()
    } else if (action === "restore") {
      root.runRestore()
    } else if (action === "adoptStream") {
      root.pollTick()
    }
    if (root.appState.enabled && !root.disabling) root.scheduleRemap(250)
  }

  function handleStillDone(code, raw) {
    var action = root.afterStillAction
    root.afterStillAction = ""
    if (action !== "startStream") return
    var data = root.parseJson(raw)
    if (root.cancelStartForDisable) {
      root.cancelStartForDisable = false
      root.streamStarting = false
      root.streamJob = null
      root.requestBgSuspended(false, "restore")
      return
    }
    if (code !== 0 || !data || !data.ok) {
      root.failStreamStart(root.streamJob, data && data.error ? String(data.error) : "")
      return
    }
    root.oweActive = false
    root.requestBgSuspended(true, "startStream")
  }

  function runRestore() {
    restoreProc.running = true
  }

  function playStreamVideo(pathKey, info, playlistId, options) {
    if (root.streamStarting || root.streamTransition) return
    var opts = options || ({})
    var targetPlaylist = playlistId ? String(playlistId) : String(root.appState.playlist || "all")
    var desiredPaused = opts.preservePaused === true && root.appState.paused === true
    var job = {
      pathKey: String(pathKey || info.path || ""),
      videoId: String(info.videoId || ""),
      playlistId: targetPlaylist,
      preservePaused: opts.preservePaused === true,
      fromPicker: opts.fromPicker === true,
      startup: opts.startup === true,
      desiredPaused: desiredPaused,
      desiredMuted: root.appState.muted === true,
      info: info,
      wasActive: root.streamActive
    }
    root.streamJob = job
    root.streamStarting = true
    root.note = ""
    root.noteIsError = false
    if (job.wasActive) {
      root.startStreamHelper()
      return
    }
    var needStill = root.oweActive || job.startup
    if (needStill) {
      root.afterStillAction = "startStream"
      stillProc.running = true
    } else {
      root.requestBgSuspended(true, "startStream")
    }
  }

  function startStreamHelper() {
    var job = root.streamJob
    if (!job) {
      root.streamStarting = false
      return
    }
    // The renderer's layer surface appears while this runs and can clear the
    // picker's focus grab; keep the picker open and re-prime its focus.
    root.keepPickerFocusUntil = Date.now() + 1500
    streamStartProc.command = [
      root.streamHelper, "start", job.videoId,
      job.desiredMuted ? "1" : "0", job.desiredPaused ? "1" : "0"
    ]
    streamStartProc.running = true
  }

  function handleStreamStartExited(code, raw) {
    var data = root.parseJson(raw)
    var job = root.streamJob
    if (root.cancelStartForDisable) {
      root.cancelStartForDisable = false
      root.streamStarting = false
      root.streamJob = null
      if (data && data.ok) {
        root.streamActive = true
        root.afterStopAction = "restore"
        if (!streamStopProc.running) streamStopProc.running = true
        else root.requestBgSuspended(false, "restore")
      } else {
        root.requestBgSuspended(false, "restore")
      }
      return
    }
    if (!job || !root.streamStarting) return
    if (data && data.ok) root.finishStreamStart(job)
    else root.failStreamStart(job, data && data.error ? String(data.error) : "")
  }

  function finishStreamStart(job) {
    root.streamStarting = false
    root.streamActive = true
    root.streamTransition = false
    root.streamJob = null
    root.oweActive = false
    root.pendingReapply = false
    root.applyFailed = false
    root.statusFailedPath = ""
    root.lastStreamVideoId = ""
    root.lastStreamPath = ""
    root.lastStreamTimePos = -1
    root.streamIgnoreWrapUntil = Date.now() + 3500
    root.setAppState({
      enabled: true,
      video: job.pathKey,
      playlist: job.playlistId,
      paused: job.desiredPaused === true
    }, true)
    root.uiPaused = job.desiredPaused === true
    root.lastPauseCommandAt = Date.now()
    root.note = ""
    root.noteIsError = false
    root.scheduleRemap(250)
    root.queueStreamAux(["mute", job.desiredMuted ? "1" : "0"])
    root.queueStreamAux(["pause", job.desiredPaused ? "1" : "0"])
    root.keepPickerFocusUntil = Date.now() + 1500
    root.touchHistory(job.info)
    root.prefetchNextAfter(job.videoId)
    root.pollTick()
    if (job.fromPicker) root.collapsePicker()
  }

  function failStreamStart(job, error) {
    if (!job) {
      root.streamStarting = false
      return
    }
    root.forgetPrefetch(job.videoId)
    var wasActive = root.streamActive
    root.streamStarting = false
    root.streamJob = null
    root.note = strings.t("status.streamError")
    if (error) root.note += " · " + String(error).slice(0, 120)
    root.noteIsError = true
    root.expanded = true
    if (wasActive) {
      root.lastStreamVideoId = ""
      root.lastStreamTimePos = -1
      root.lastStreamPath = ""
      root.scheduleRemap(250)
      return
    }
    root.streamActive = false
    root.afterStopAction = "failUnsuspend"
    if (!streamStopProc.running) streamStopProc.running = true
  }

  function handleStreamStopDone() {
    var action = root.afterStopAction
    root.afterStopAction = ""
    root.streamActive = false
    root.streamStarting = false
    root.streamJob = null
    root.lastStreamVideoId = ""
    root.lastStreamPath = ""
    root.lastStreamTimePos = -1
    root.lastPauseCommandAt = 0
    if (action === "playLocal") {
      root.requestBgSuspended(false, "playLocal")
    } else if (action === "restore") {
      root.requestBgSuspended(false, "restore")
    } else {
      root.streamTransition = false
      root.requestBgSuspended(false, "")
    }
  }

  function playLocalVideo(pathKey, info, playlistId, options) {
    if (root.streamStarting || root.streamTransition) return
    var opts = options || ({})
    if (root.streamActive) {
      root.streamTransition = true
      root.pendingLocalJob = { path: pathKey, playlistId: playlistId, opts: opts }
      root.afterStopAction = "playLocal"
      if (!streamStopProc.running) streamStopProc.running = true
      return
    }
    root.startLocalPlayNow(pathKey, playlistId, opts)
  }

  function finalizeLocalPlay() {
    var job = root.pendingLocalJob
    root.pendingLocalJob = null
    root.streamTransition = false
    if (!job) return
    root.startLocalPlayNow(job.path, job.playlistId, job.opts || ({}))
  }

  function startLocalPlayNow(pathKey, playlistId, opts) {
    var p = String(pathKey || "")
    if (!root.validPath(p) || !root.videoExt(p)) {
      root.note = strings.t("status.errorPlay")
      root.noteIsError = true
      return
    }
    var o = opts || ({})
    var targetPlaylist = playlistId ? String(playlistId) : String(root.appState.playlist || "all")
    var patch = { enabled: true, video: p, playlist: targetPlaylist }
    if (!o.preservePaused) patch.paused = false
    root.setAppState(patch, true)
    if (!o.preservePaused) {
      root.uiPaused = false
      root.lastPauseCommandAt = 0
    }
    root.note = ""
    root.noteIsError = false
    root.oweActive = true
    root.keepPickerFocusUntil = Date.now() + 1500
    root.runPlay(p, { preservePaused: o.preservePaused === true })
    if (o.fromPicker === true) root.collapsePicker()
  }

  function handleStreamStatus(raw) {
    if (!raw || root.disabling) return
    var st = root.parseJson(raw)
    if (!st || !st.ok) return
    if (!root.appState.enabled) return
    if (!root.streamActive && !root.streamStarting) return
    if (root.streamStarting || root.streamTransition) return
    var now = Date.now()
    if (!st.running || !st.ipc) {
      root.streamActive = false
      root.note = strings.t("status.streamStopped")
      root.noteIsError = true
      root.expanded = true
      root.lastStreamVideoId = ""
      root.lastStreamTimePos = -1
      root.afterStopAction = "failUnsuspend"
      if (!streamStopProc.running) streamStopProc.running = true
      return
    }
    var bg = String(st.background || "")
    if (bg && /\.(jpg|jpeg|png|bmp|webp)$/i.test(bg)
        && !root.samePath(bg, root.appState.previousBackground)) {
      root.setAppState({ previousBackground: bg }, true)
    }
    if (now - root.lastPauseCommandAt > 1200) root.uiPaused = st.paused === true
    var vid = String(st.videoId || "")
    var curInfo = root.currentVideoInfo
    if (!vid || !curInfo || String(curInfo.videoId || "") !== vid) {
      root.lastStreamVideoId = ""
      root.lastStreamTimePos = -1
      return
    }
    var path = String(st.path || "")
    var pos = Number(st.time_pos)
    if (!isFinite(pos)) pos = -1
    var paused = st.paused === true
    if (vid !== root.lastStreamVideoId || path !== root.lastStreamPath) {
      root.lastStreamVideoId = vid
      root.lastStreamPath = path
      root.lastStreamTimePos = pos
      return
    }
    if (!paused && pos >= 0 && root.lastStreamTimePos >= 0 && now > root.streamIgnoreWrapUntil
        && root.lastStreamTimePos > 2.0 && pos < root.lastStreamTimePos - 2.0) {
      root.onStreamEnded(vid)
      return
    }
    root.lastStreamTimePos = pos
  }

  function onStreamEnded(videoId) {
    if (!root.appState.enabled || root.disabling || root.streamStarting || root.streamTransition) return
    if (!root.appState.video || !root.autoAdvance) return
    var info = root.currentVideoInfo
    if (!info || String(info.videoId || "") !== String(videoId || "")) return
    var vids = root.currentVideos
    if (!vids || vids.length <= 1) return
    var index = -1
    for (var i = 0; i < vids.length; i++) {
      if (vids[i] && String(vids[i].videoId || "") === String(videoId)) { index = i; break }
    }
    if (index < 0) return
    var next = index + 1
    if (next >= vids.length) {
      if (!root.appState.loopPlaylist) {
        root.setPaused(true)
        return
      }
      next = 0
    }
    root.streamIgnoreWrapUntil = Date.now() + 4500
    root.lastStreamVideoId = ""
    root.lastStreamTimePos = -1
    root.playVideo(vids[next].path, String(root.appState.playlist || "all"), {
      info: vids[next],
      auto: true
    })
  }

  // ------------------------------------------------------------ background play

  function playRequest(path) {
    var p = String(path || "")
    if (!root.validPath(p) || !root.videoExt(p)) {
      root.note = strings.t("status.errorPlay")
      root.noteIsError = true
      return "invalid"
    }
    if (!root.appState.enabled) {
      root.enableFeature(p, false)
      return "ok"
    }
    root.playVideo(p, root.playlistForVideoPath(p), {})
    return "ok"
  }

  function playVideo(path, playlistId, options) {
    var p = String(path || "")
    if (!root.validPath(p) || !root.videoExt(p)) {
      root.note = strings.t("status.errorPlay")
      root.noteIsError = true
      return
    }
    var opts = options || ({})
    if (root.streamStarting || root.streamTransition) return
    if (!root.appState.enabled) {
      root.enableFeature(p, opts.expand === true)
      return
    }
    var info = opts.info || root.videoForPath(p)
    if (info && info.videoId) root.playStreamVideo(p, info, playlistId, opts)
    else root.playLocalVideo(p, info, playlistId, opts)
  }

  function runPlay(path, options) {
    var job = { path: String(path || ""), preservePaused: options && options.preservePaused === true }
    if (setBgProc.running) {
      root.pendingPlay = job
      return
    }
    root.startPlayJob(job)
  }

  function startPlayJob(job) {
    root.currentPlayJob = job
    root.switching = true
    root.lastTimePos = -1
    root.lastRenderPath = ""
    root.lastSwitchAt = Date.now()
    root.ignoreWrapUntil = root.lastSwitchAt + 3500
    root.applyFailed = false
    root.pendingReapply = false
    root.lastReapplyAt = root.lastSwitchAt
    root.statusFailedPath = ""
    setBgProc.command = [root.helper, "set-bg", job.path]
    setBgProc.running = true
  }

  function togglePause() {
    if (!root.appState.enabled) return
    if (!root.appState.video) {
      root.openPicker()
      return
    }
    root.setPaused(!root.uiPaused)
  }

  function setPaused(paused) {
    if (!root.appState.enabled) return
    var next = paused === true
    root.uiPaused = next
    root.lastPauseCommandAt = Date.now()
    root.setAppState({ paused: next }, true)
    if (root.streamJob) root.streamJob.desiredPaused = next
    if (root.streamActive) {
      root.queueStreamAux(["pause", next ? "1" : "0"])
    } else if (!root.streamStarting) {
      Quickshell.execDetached([root.oweBin, next ? "pause" : "resume"])
    }
  }

  function stepVideo(delta) {
    if (!root.appState.enabled) return
    if (setBgProc.running || root.disabling || root.streamStarting || root.streamTransition) return
    var vids = root.currentVideos
    if (!vids || vids.length === 0) return
    var index = -1
    for (var i = 0; i < vids.length; i++) {
      if (vids[i] && root.samePath(vids[i].path, root.appState.video)) { index = i; break }
    }
    var next
    if (index < 0) next = delta > 0 ? 0 : vids.length - 1
    else next = ((index + delta) % vids.length + vids.length) % vids.length
    root.playVideo(vids[next].path, String(root.appState.playlist || "all"), {})
  }

  function toggleLoop() {
    root.setAppState({ loopPlaylist: !root.appState.loopPlaylist }, true)
  }

  function toggleMute() {
    if (!root.appState.enabled) return
    var next = !root.appState.muted
    root.setAppState({ muted: next }, true)
    if (root.streamJob) root.streamJob.desiredMuted = next
    if (root.streamActive) {
      root.queueStreamAux(["mute", next ? "1" : "0"])
    } else if (!root.streamStarting) {
      root.requestMute(next, next ? 4 : 0)
    }
  }

  function requestMute(muted, retries) {
    if (!root.appState.enabled) return
    var base = root.baseName(root.appState.video)
    if (!base) return
    var job = {
      muted: muted === true,
      retries: typeof retries === "number" ? retries : 0,
      base: base
    }
    if (muteProc.running) {
      root.muteNext = job
      return
    }
    root.runMuteJob(job)
  }

  function runMuteJob(job) {
    root.muteJob = job
    muteProc.command = [root.helper, "mute", job.muted ? "1" : "0", job.base]
    muteProc.running = true
  }

  // ------------------------------------------------------------------- polling

  function pollTick() {
    if (!root.appState.enabled) return
    if (!root.disabling) {
      if (root.streamActive || root.streamStarting) {
        if (!streamStatusProc.running) streamStatusProc.running = true
      } else {
        if (!statusProc.running) statusProc.running = true
        if (!renderProc.running) renderProc.running = true
      }
    }
    if (root.pendingReapply && !root.currentIsStream && !root.streamActive && !root.streamStarting) {
      root.maybeReapply()
    }
  }

  function startSettlePolls() {
    settlePollTimer.ticks = 0
    settlePollTimer.restart()
  }

  function scheduleRemap(delay) {
    if (!root.appState.enabled) return
    remapScheduleTimer.interval = typeof delay === "number" ? delay : 250
    remapScheduleTimer.restart()
  }

  // Omarchy's video background click layer is a fullscreen surface in the same
  // Bottom layer as this panel. Remapping the panel once the renderer takes over
  // puts our surface above it again so clicks reach the controls.
  function remapPanel() {
    if (!root.appState.enabled) return
    root.panelMapped = false
    remapHideTimer.restart()
  }

  function maybeReapply() {
    if (!root.pendingReapply || !root.appState.enabled || root.applyFailed || root.disabling) return
    if (root.currentIsStream || root.streamActive || root.streamStarting || root.streamTransition) return
    if (!root.appState.video || !root.videoExt(root.appState.video)) return
    var now = Date.now()
    if (now < root.startupAt + 3000) return
    if (now < root.lastReapplyAt + 3000) return
    if (introBusyProc.running) return
    introBusyProc.running = true
  }

  function handleStatus(raw) {
    if (!raw || root.disabling) return
    if (root.streamActive || root.streamStarting || root.streamTransition || root.currentIsStream) return
    var status
    try { status = JSON.parse(String(raw)) } catch (e) { return }
    root.lastStatus = status
    if (!root.appState.enabled) return
    var now = Date.now()
    var sourcePath = String(status.source_path || "")
    var sourceKind = String(status.source_kind || "")
    var failedPath = String(status.failed_path || "")
    var manual = status.manual_pause === true
    var engine = String(status.engine || "")
    if (engine !== root.lastEngine) {
      root.lastEngine = engine
      if (engine === "renderer" && sourceKind === "video") {
        root.scheduleRemap(250)
        if (root.appState.muted) root.requestMute(true, 4)
      }
    }
    if (now - root.lastPauseCommandAt > 1200) root.uiPaused = status.paused === true
    if (manual !== (root.appState.paused === true) && now - root.lastPauseCommandAt > 1500) {
      root.setAppState({ paused: manual }, true)
    }
    if (failedPath && root.appState.video && root.samePath(failedPath, root.appState.video)) {
      root.note = strings.t("status.errorPlay")
      root.noteIsError = true
      root.statusFailedPath = failedPath
      root.applyFailed = true
    } else if (root.statusFailedPath && root.samePath(root.statusFailedPath, root.appState.video)) {
      root.statusFailedPath = ""
    }
    var video = String(root.appState.video || "")
    if (!sourcePath || !video) return
    var settled = !root.switching && now - root.lastSwitchAt > 6000
    if (sourceKind === "video") {
      if (!root.samePath(sourcePath, video)) {
        if (settled && root.videoExt(sourcePath)) {
          // A video was chosen outside the panel: follow it instead of fighting.
          root.ignoreWrapUntil = now + 2500
          root.lastRenderPath = ""
          root.lastTimePos = -1
          root.pendingReapply = false
          root.applyFailed = false
          root.setAppState({ video: sourcePath, paused: false }, true)
          root.uiPaused = false
          root.note = ""
          root.noteIsError = false
          if (root.appState.muted) root.requestMute(true, 3)
        }
      } else if (root.statusFailedPath === "") {
        root.pendingReapply = false
        if (status.media_ready === true) root.applyFailed = false
      }
    } else if (sourceKind === "still" || sourceKind === "gif") {
      if (!root.samePath(sourcePath, video)) {
        if (!root.samePath(sourcePath, root.appState.previousBackground)) {
          root.setAppState({ previousBackground: sourcePath }, true)
        }
        if (settled && !root.applyFailed) root.pendingReapply = true
      }
    }
  }

  function handleRender(raw) {
    if (!raw || root.disabling) return
    if (root.streamActive || root.streamStarting || root.streamTransition || root.currentIsStream) return
    var render
    try { render = JSON.parse(String(raw)) } catch (e) { return }
    if (!root.appState.enabled) return
    if (String(render.kind || "") !== "video") {
      root.lastRenderPath = ""
      return
    }
    var path = String(render.path || "")
    var pos = Number(render.time_pos)
    if (!isFinite(pos)) pos = -1
    var paused = render.paused === true
    var now = Date.now()
    if (path !== root.lastRenderPath) {
      root.lastRenderPath = path
      root.lastTimePos = pos
      if (root.samePath(path, root.appState.video) && root.appState.muted) {
        root.requestMute(true, 2)
      }
      return
    }
    if (!paused && pos >= 0 && root.lastTimePos >= 0 && now > root.ignoreWrapUntil
        && root.lastTimePos > 2.0 && pos < root.lastTimePos - 2.0) {
      root.onVideoEnded(path)
      return
    }
    root.lastTimePos = pos
  }

  function onVideoEnded(path) {
    if (!root.appState.enabled || root.disabling || root.switching || root.streamActive || root.streamStarting) return
    if (!root.samePath(path, root.appState.video)) return
    if (!root.autoAdvance || setBgProc.running) return
    var vids = root.currentVideos
    if (!vids || vids.length <= 1) return
    var index = -1
    for (var i = 0; i < vids.length; i++) {
      if (vids[i] && root.samePath(vids[i].path, root.appState.video)) { index = i; break }
    }
    if (index < 0) return
    var next = index + 1
    if (next >= vids.length) {
      if (!root.appState.loopPlaylist) {
        root.setPaused(true)
        return
      }
      next = 0
    }
    root.ignoreWrapUntil = Date.now() + 4000
    root.lastTimePos = -1
    root.lastRenderPath = ""
    root.playVideo(vids[next].path, String(root.appState.playlist || "all"), {})
  }

  // -------------------------------------------------------------------- rescan

  function rescan() {
    if (scanProc.running) {
      root.scanAgain = true
      return
    }
    root.scanning = true
    root.scanError = ""
    scanProc.running = true
  }

  function handleScan(code, raw) {
    root.scanning = false
    if (code !== 0) {
      root.scanError = strings.t("status.scanFailed")
      root.scanLoaded = true
      root.maybeAutoPlay()
      if (root.scanAgain) { root.scanAgain = false; root.rescan() }
      return
    }
    var data
    try { data = JSON.parse(String(raw || "{}")) } catch (e) {
      root.scanError = strings.t("status.scanFailed")
      root.scanLoaded = true
      root.maybeAutoPlay()
      if (root.scanAgain) { root.scanAgain = false; root.rescan() }
      return
    }
    root.playlists = Array.isArray(data.playlists) ? data.playlists : []
    root.libraryDir = String(data.libraryDir || root.libraryDir)
    root.configPath = String(data.configPath || root.configPath)
    root.autoAdvance = data.autoAdvance !== false
    root.truncated = data.truncated === true
    root.scanLoaded = true
    root.scanError = ""
    if (!root.findPlaylist(root.browsePlaylistId)) root.browsePlaylistId = "all"
    if (root.scanAgain) {
      root.scanAgain = false
      root.rescan()
      return
    }
    root.maybeAutoPlay()
    if (root.expanded) Qt.callLater(function() { root.prefetchVisibleRows() })
  }

  function statusJson() {
    return JSON.stringify({
      enabled: root.appState.enabled === true,
      video: String(root.appState.video || ""),
      playlist: String(root.appState.playlist || "all"),
      muted: root.appState.muted === true,
      paused: root.uiPaused === true,
      loopPlaylist: root.appState.loopPlaylist === true,
      autoAdvance: root.autoAdvance === true,
      currentPlaylist: String(root.currentPlaylist.id || ""),
      currentVideos: root.currentVideos.length,
      libraryDir: root.libraryDir,
      playlists: root.playlistList.length,
      streaming: root.streamActive === true,
      streamStarting: root.streamStarting === true,
      expanded: root.expanded === true,
      panelMapped: root.panelMapped === true,
      focusPrimed: root.focusPrimed === true,
      currentIsStream: root.currentIsStream === true,
      oweActive: root.oweActive === true,
      pruned: root.streamPruneResult
    })
  }

  function open(payloadJson) {
    var payload = ({})
    try { payload = JSON.parse(String(payloadJson || "{}")) } catch (e) { payload = ({}) }
    var requested = payload && typeof payload.path === "string" ? payload.path : ""
    if (!root.appState.enabled) {
      root.enableFeature(requested, true)
    } else {
      if (requested !== "" && root.validPath(requested) && root.videoExt(requested)) {
        root.playRequest(requested)
      }
      root.openPicker()
    }
  }

  function close() {
    root.collapsePicker()
  }

  function reprimeFocus() {
    root.focusPrimed = false
    focusPrimeTimer.restart()
  }

  Component.onCompleted: {
    Qt.callLater(function() {
      if (!stateProc.running) stateProc.running = true
    })
  }

  Component.onDestruction: {
    if (root.appState.enabled === true) {
      Quickshell.execDetached([root.helper, "cleanup", root.pluginId])
    }
  }

  // ------------------------------------------------------------------ processes

  Process {
    id: stateProc
    command: [root.helper, "state"]
    stdout: StdioCollector { id: stateOut }
    onExited: function(code) {
      if (code !== 0) {
        root.note = strings.t("status.helperMissing")
        root.noteIsError = true
        return
      }
      var data
      try { data = JSON.parse(String(stateOut.text || "{}")) } catch (e) {
        root.note = strings.t("status.helperMissing")
        root.noteIsError = true
        return
      }
      root.appState = Object.assign({}, root.defaultState, data)
      root.browsePlaylistId = String(root.appState.playlist || "all")
      root.stateLoaded = true
      root.afterStateLoaded()
    }
  }

  Process {
    id: persistProc
    stdout: StdioCollector { id: persistOut }
    onExited: function(code) { root.runPersistQueue() }
  }

  Process {
    id: savePrevProc
    command: [root.helper, "save-previous"]
    stdout: StdioCollector { id: savePrevOut }
    onExited: function(code) {
      var data = ({})
      try { data = JSON.parse(String(savePrevOut.text || "{}")) } catch (e) { data = ({}) }
      root.finishEnable(data && data.previousBackground ? String(data.previousBackground) : "")
    }
  }

  Process {
    id: restoreProc
    command: [root.helper, "restore"]
    stdout: StdioCollector { id: restoreOut }
    onExited: function(code) {
      var data = ({})
      try { data = JSON.parse(String(restoreOut.text || "{}")) } catch (e) { data = ({}) }
      root.busy = false
      root.disabling = false
      if (code === 0 && data && data.ok) {
        root.setAppState({ enabled: false, paused: false }, false)
        root.expanded = false
        root.pendingReapply = false
        root.pendingAutoPlay = false
        root.switching = false
        root.applyFailed = false
        root.uiPaused = false
        root.lastRenderPath = ""
        root.lastTimePos = -1
        root.panelMapped = true
        root.lastEngine = ""
        root.note = ""
        root.noteIsError = false
        root.hoverHint = ""
        root.loadingPlaylist = false
        root.pendingPlaylistId = ""
        root.streamActive = false
        root.streamStarting = false
        root.streamTransition = false
        root.streamJob = null
        root.pendingLocalJob = null
        root.oweActive = false
        root.cancelStartForDisable = false
        root.afterStillAction = ""
        root.afterBgAction = ""
        root.afterStopAction = ""
        root.streamAuxQueue = []
        root.lastStreamVideoId = ""
        root.lastStreamPath = ""
        root.lastStreamTimePos = -1
        root.resetSearchState()
        settlePollTimer.stop()
      } else {
        root.note = strings.t("status.errorRestore")
        root.noteIsError = true
        root.expanded = true
      }
    }
  }

  Process {
    id: setBgProc
    stdout: StdioCollector { id: setBgOut }
    onExited: function(code) {
      var data = ({})
      try { data = JSON.parse(String(setBgOut.text || "{}")) } catch (e) { data = ({}) }
      var job = root.currentPlayJob
      root.switching = false
      if (code === 0 && data && data.ok) {
        root.applyFailed = false
        root.note = ""
        root.noteIsError = false
        root.startSettlePolls()
        root.lastPauseCommandAt = Date.now()
        if (job && job.preservePaused && root.appState.paused === true) {
          root.uiPaused = true
          Quickshell.execDetached([root.oweBin, "pause"])
        } else {
          root.uiPaused = false
          Quickshell.execDetached([root.oweBin, "resume"])
        }
        root.requestMute(root.appState.muted, 4)
      } else {
        root.applyFailed = true
        root.note = strings.t("status.errorPlay")
        root.noteIsError = true
        root.expanded = true
      }
      if (root.pendingPlay) {
        var next = root.pendingPlay
        root.pendingPlay = null
        root.startPlayJob(next)
      }
    }
  }

  Process {
    id: muteProc
    stdout: StdioCollector { id: muteOut }
    onExited: function(code) {
      var data = ({})
      try { data = JSON.parse(String(muteOut.text || "{}")) } catch (e) { data = ({}) }
      var job = root.muteJob
      root.muteJob = null
      if (job && job.muted && code === 0 && data && data.count === 0
          && root.appState.enabled && root.appState.muted && job.retries > 0) {
        root.pendingMuteRetry = { muted: true, retries: job.retries - 1, base: job.base }
        muteRetryTimer.restart()
        return
      }
      if (root.muteNext) {
        var next = root.muteNext
        root.muteNext = null
        root.runMuteJob(next)
      }
    }
  }

  Process {
    id: statusProc
    command: [root.oweBin, "status"]
    stdout: StdioCollector { id: statusOut }
    onExited: function(code) {
      if (code === 0) root.handleStatus(String(statusOut.text || ""))
    }
  }

  Process {
    id: renderProc
    command: [root.oweBin, "render-status"]
    stdout: StdioCollector { id: renderOut }
    onExited: function(code) {
      if (code === 0) root.handleRender(String(renderOut.text || ""))
    }
  }

  Process {
    id: scanProc
    command: [root.helper, "scan"]
    stdout: StdioCollector { id: scanOut }
    onExited: function(code) {
      root.handleScan(code, String(scanOut.text || ""))
    }
  }

  Process {
    id: introBusyProc
    command: ["/usr/bin/omarchy-shell", "shell", "themeIntroBusy"]
    stdout: StdioCollector { id: introBusyOut }
    onExited: function(code) {
      if (!root.pendingReapply || !root.appState.enabled || root.disabling) return
      if (root.currentIsStream || root.streamActive || root.streamStarting) return
      var text = String(introBusyOut.text || "").trim()
      if (text === "pending") return
      root.pendingReapply = false
      root.lastReapplyAt = Date.now()
      if (root.appState.video && root.validPath(root.appState.video) && root.videoExt(root.appState.video)) {
        root.playVideo(root.appState.video, root.appState.playlist, { preservePaused: true })
      }
    }
  }

  Process {
    id: historyProc
    command: [root.youtubeHelper, "history"]
    stdout: StdioCollector { id: historyOut }
    onExited: function(code) {
      var data = root.parseJson(historyOut.text)
      if (data && data.ok) root.updateHistory(data.history)
      root.historyDone = true
      root.tryResumeStartup()
    }
  }

  Process {
    id: ytPlaylistsProc
    command: [root.youtubeHelper, "playlists"]
    stdout: StdioCollector { id: ytPlaylistsOut }
    onExited: function(code) {
      var data = root.parseJson(ytPlaylistsOut.text)
      if (data && data.ok && Array.isArray(data.playlists)) root.ytPlaylists = data.playlists
      root.ytPlaylistsDone = true
      root.tryResumeStartup()
    }
  }

  Process {
    id: forgetPlaylistProc
    stdout: StdioCollector { id: forgetPlaylistOut }
    onExited: function(code) {
      var data = root.parseJson(forgetPlaylistOut.text)
      if (data && data.ok && Array.isArray(data.playlists)) root.ytPlaylists = data.playlists
      if (String(root.browsePlaylistId || "").indexOf("ytpl:") === 0 && root.findPlaylist(root.browsePlaylistId) === null) {
        root.browsePlaylistId = "all"
      }
      root.note = root.noteIsError ? root.note : ""
    }
  }

  Process {
    id: stillProc
    command: [root.helper, "show-still"]
    stdout: StdioCollector { id: stillOut }
    onExited: function(code) {
      root.handleStillDone(code, String(stillOut.text || ""))
    }
  }

  Process {
    id: bgSuspendProc
    stdout: StdioCollector { id: bgSuspendOut }
    onExited: function(code) {
      root.handleBgSuspendDone()
    }
  }

  Process {
    id: startupStreamProc
    command: [root.streamHelper, "status"]
    stdout: StdioCollector { id: startupStreamOut }
    onExited: function(code) {
      root.handleStartupStreamStatus(String(startupStreamOut.text || ""))
    }
  }

  Process {
    id: streamStartProc
    stdout: StdioCollector { id: streamStartOut }
    onExited: function(code) {
      root.handleStreamStartExited(code, String(streamStartOut.text || ""))
    }
  }

  Process {
    id: streamStopProc
    command: [root.streamHelper, "stop"]
    stdout: StdioCollector { id: streamStopOut }
    onExited: function(code) {
      root.handleStreamStopDone()
    }
  }

  Process {
    id: streamStatusProc
    command: [root.streamHelper, "status"]
    stdout: StdioCollector { id: streamStatusOut }
    onExited: function(code) {
      root.handleStreamStatus(String(streamStatusOut.text || ""))
    }
  }

  Process {
    id: streamAuxProc
    stdout: StdioCollector { id: streamAuxOut }
    onExited: function(code) {
      root.runStreamAuxQueue()
    }
  }

  Process {
    id: touchProc
    stdout: StdioCollector { id: touchOut }
    onExited: function(code) {
      var data = root.parseJson(touchOut.text)
      if (data && data.ok) {
        if (data.history) root.updateHistory(data.history)
        else if (data.entry && data.entry.id) { /* no list; touch only returns history for existing entries */ }
      }
      if (root.pendingTouchJob) {
        var next = root.pendingTouchJob
        root.pendingTouchJob = null
        root.startTouchJob(next)
      }
    }
  }

  Process {
    id: pruneProc
    command: [root.youtubeHelper, "prune"]
    stdout: StdioCollector { id: pruneOut }
    onExited: function(code) {
      var data = root.parseJson(pruneOut.text)
      if (data && data.ok) root.streamPruneResult = data
    }
  }

  Process {
    id: linkProc
    stdout: StdioCollector { id: linkOut }
    onExited: function(code) {
      var data = root.parseJson(linkOut.text)
      var jobText = root.linkJobText
      if (data && data.ok && data.entry) {
        root.updateHistory(data.history)
        if (data.entry.videoId) root.prefetchVideo(data.entry.videoId)
        if (root.queryText === jobText) {
          root.linkEntry = data.entry
          root.linkPending = false
          root.linkError = ""
        }
      } else if (root.queryText === jobText) {
        root.linkEntry = null
        root.linkPending = false
        root.linkError = strings.t("status.linkError")
      }
      if (root.pendingLinkText !== "") {
        var next = root.pendingLinkText
        root.pendingLinkText = ""
        if (root.queryText === next && root.looksLikeYouTubeUrl(next)) root.resolveLinkNow()
      }
    }
  }

  Process {
    id: searchProc
    stdout: StdioCollector { id: searchOut }
    onExited: function(code) {
      var data = root.parseJson(searchOut.text)
      var jobText = root.searchJobText
      if (root.queryText === jobText) {
        if (data && data.ok) {
          root.ytResults = Array.isArray(data.results) ? data.results : []
          root.searchError = ""
        } else {
          root.ytResults = []
          root.searchError = strings.t("status.searchError")
        }
        root.searching = false
        root.selectedRow = -1
        Qt.callLater(function() { root.prefetchVisibleRows() })
      }
      if (root.pendingSearchText !== "") {
        var next = root.pendingSearchText
        root.pendingSearchText = ""
        if (next === root.queryText && next !== "" && !root.looksLikeYouTubeUrl(next)) {
          root.startSearch(next)
          return
        }
      }
    }
  }

  Process {
    id: playlistProc
    stdout: StdioCollector { id: playlistOut }
    onExited: function(code) {
      var data = root.parseJson(playlistOut.text)
      if (root.disabling || !root.appState.enabled) {
        root.loadingPlaylist = false
        return
      }
      root.loadingPlaylist = false
      if (data && data.ok && data.playlist) {
        root.updateHistory(data.history)
        root.mergeYtPlaylist(data.playlist)
        root.resetSearchState()
        root.browsePlaylistId = String(data.playlist.id)
        root.expanded = true
        root.hoverHint = ""
        root.note = ""
        root.noteIsError = false
        Qt.callLater(function() { root.prefetchVisibleRows() })
      } else {
        root.note = strings.t("status.playlistError")
        root.noteIsError = true
        root.expanded = true
      }
      if (root.pendingPlaylistId !== "") {
        var next = root.pendingPlaylistId
        root.pendingPlaylistId = ""
        root.openYouTubePlaylist(next)
      }
    }
  }

  Process {
    id: rememberProc
    stdout: StdioCollector { id: rememberOut }
    onExited: function(code) {
      var data = root.parseJson(rememberOut.text)
      var result = root.rememberJob
      root.rememberJob = null
      if (data && data.ok && data.entry) {
        root.updateHistory(data.history)
        root.playVideo(String(data.entry.path || ""), "yt-history", {
          fromPicker: true,
          info: data.entry
        })
      } else {
        root.note = strings.t("status.errorPlay")
        root.noteIsError = true
        root.expanded = true
      }
    }
  }

  Process {
    id: removeProc
    stdout: StdioCollector { id: removeOut }
    onExited: function(code) {
      var data = root.parseJson(removeOut.text)
      if (data && data.ok) root.updateHistory(data.history)
    }
  }

  Process {
    id: pasteProc
    command: ["/usr/bin/wl-paste", "--no-newline"]
    stdout: StdioCollector { id: pasteOut }
    onExited: function(code) {
      if (code !== 0) return
      var text = String(pasteOut.text || "").replace(/[\r\n\t]+/g, " ").trim().slice(0, 400)
      if (!text) return
      if (searchField.text !== text) {
        searchField.text = text
      } else {
        root.searchText = text
        root.onSearchTextChanged()
      }
    }
  }

  Timer {
    id: inputTimer
    interval: 260
    repeat: false
    onTriggered: root.handleInputTimer()
  }

  Timer {
    id: pollTimer
    interval: root.needsAdvance ? 1800 : 4000
    repeat: true
    running: root.stateLoaded && root.appState.enabled && String(root.appState.video || "") !== ""
    onTriggered: root.pollTick()
  }

  Timer {
    id: settlePollTimer
    interval: 600
    repeat: true
    running: false
    property int ticks: 0
    onTriggered: {
      root.pollTick()
      ticks += 1
      if (ticks >= 6) {
        stop()
        ticks = 0
      }
    }
  }

  Timer {
    id: remapScheduleTimer
    interval: 250
    repeat: false
    onTriggered: root.remapPanel()
  }

  Timer {
    id: remapHideTimer
    interval: 40
    repeat: false
    onTriggered: if (root.appState.enabled) root.panelMapped = true
  }

  Timer {
    id: muteRetryTimer
    interval: 650
    repeat: false
    onTriggered: {
      var job = root.pendingMuteRetry
      root.pendingMuteRetry = null
      if (!job || !root.appState.enabled || !root.appState.muted) return
      if (root.baseName(root.appState.video) !== job.base) return
      root.requestMute(true, job.retries)
    }
  }

  Timer {
    id: pruneTimer
    interval: 24 * 60 * 60 * 1000
    repeat: true
    running: root.stateLoaded
    triggeredOnStart: false
    onTriggered: root.runPrune()
  }

  Timer {
    id: hoverPrefetchTimer
    interval: 180
    repeat: false
    onTriggered: {
      if (root.hoverPrefetchId !== "") root.prefetchVideo(root.hoverPrefetchId)
    }
  }

  // ---------------------------------------------------------------------- IPC

  ShellIpc {
    target: "videobg"

    function ping(): string { return "ok" }

    function enable(): string {
      if (!root.appState.enabled) root.enableFeature("", false)
      return "ok"
    }

    function disable(): string {
      root.disableFeature()
      return "ok"
    }

    function toggle(): string {
      if (root.appState.enabled) root.disableFeature()
      else root.enableFeature("", false)
      return "ok"
    }

    function show(): string {
      root.open("{}")
      return "ok"
    }

    function play(path: string): string { return root.playRequest(path) }
    function next(): string { root.stepVideo(1); return "ok" }
    function prev(): string { root.stepVideo(-1); return "ok" }
    function pause(): void { root.setPaused(true) }
    function resume(): void { root.setPaused(false) }
    function status(): string { return root.statusJson() }
  }

  // --------------------------------------------------------------- UI pieces

  component IconButton: Rectangle {
    id: button

    property string glyph: ""
    property string hint: ""
    property bool lit: false
    property bool interactive: true
    signal triggered()
    signal hoverChanged(bool hovered)

    implicitWidth: Style.space(26)
    implicitHeight: Style.space(26)
    width: implicitWidth
    height: implicitHeight
    radius: Style.cornerRadius
    color: mouse.containsMouse && interactive
      ? Util.alpha(Commons.Color.popups.text, 0.12) : "transparent"
    opacity: interactive ? 1 : 0.35

    Text {
      anchors.centerIn: parent
      textFormat: Text.PlainText
      text: button.glyph
      color: button.lit ? Commons.Color.accent : Commons.Color.popups.text
      font.family: Style.font.family
      font.pixelSize: Style.font.icon
    }

    MouseArea {
      id: mouse
      anchors.fill: parent
      hoverEnabled: true
      cursorShape: button.interactive ? Qt.PointingHandCursor : Qt.ArrowCursor
      onContainsMouseChanged: button.hoverChanged(containsMouse)
      onClicked: if (button.interactive) button.triggered()
    }
  }

  PanelWindow {
    id: panel

    visible: root.stateLoaded && root.appState.enabled && root.panelMapped
    screen: Quickshell.screens.length > 0 ? Quickshell.screens[0] : null
    color: "transparent"
    anchors {
      bottom: true
      right: true
    }
    margins {
      bottom: root.edgeMargin
      right: root.edgeMargin
    }
    implicitWidth: root.cardWidth
    implicitHeight: root.windowHeight
    exclusiveZone: 0
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.namespace: "omarchy-videobg"
    WlrLayershell.layer: root.expanded ? WlrLayer.Top : WlrLayer.Bottom
    WlrLayershell.keyboardFocus: root.expanded
      ? (root.focusPrimed ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.Exclusive)
      : WlrKeyboardFocus.None

    // A remap (or the first map when enabling from off) recreates the layer
    // surface; take keyboard focus back once it is on screen.
    onVisibleChanged: if (visible && root.expanded) root.reprimeFocus()

    Binding { target: panel.contentItem; property: "LayoutMirroring.enabled"; value: root.rtl }
    Binding { target: panel.contentItem; property: "LayoutMirroring.childrenInherit"; value: true }

    HyprlandFocusGrab {
      active: root.expanded && root.focusPrimed
      windows: [panel]
      onCleared: {
        // Our own renderer mapping a surface (stream/local startup, remap)
        // clears the grab; keep the picker open and take focus back instead
        // of letting typed text fall through to the window behind.
        if (root.expanded && (root.streamStarting || root.streamTransition || root.switching
            || Date.now() < root.keepPickerFocusUntil)) {
          root.reprimeFocus()
          return
        }
        root.collapsePicker()
      }
    }

    Timer {
      id: focusPrimeTimer
      interval: 80
      repeat: false
      onTriggered: {
        if (!root.expanded) return
        root.focusPrimed = true
        Qt.callLater(function() {
          if (root.expanded) searchField.forceActiveFocus()
        })
      }
    }

    Connections {
      target: root
      function onExpandedChanged() {
        if (root.expanded) {
          root.focusPrimed = false
          focusPrimeTimer.restart()
          Qt.callLater(function() {
            if (root.expanded) searchField.forceActiveFocus()
          })
        } else {
          focusPrimeTimer.stop()
          root.focusPrimed = false
        }
      }
    }

    mask: Region {
      item: root.expanded ? expandedCard : pill
    }

    // ------------------------------------------------------------- expanded card
    BorderSurface {
      id: expandedCard

      visible: root.expanded || opacity > 0
      anchors.right: parent.right
      anchors.bottom: parent.bottom
      width: root.cardWidth
      height: root.expandedHeight
      z: 2
      radius: Style.cornerRadius
      color: root.background
      borderSpec: root.borderSpec
      opacity: root.expanded ? 1 : 0
      scale: root.expanded ? 1 : 0.97
      transformOrigin: Item.BottomRight

      Behavior on opacity {
        NumberAnimation {
          duration: Style.duration(root.expanded ? 180 : 120)
          easing.type: Easing.OutCubic
        }
      }
      Behavior on scale {
        NumberAnimation {
          duration: Style.duration(root.expanded ? 180 : 120)
          easing.type: Easing.Bezier
          easing.bezierCurve: Style.easeOut
        }
      }
      Behavior on height {
        NumberAnimation {
          duration: Style.duration(160)
          easing.type: Easing.OutCubic
        }
      }

      Column {
        anchors.fill: parent
        anchors.margins: root.pad
        spacing: root.gap

        // Header
        Item {
          width: parent.width
          height: root.headerHeight

          Text {
            anchors.left: parent.left
            anchors.right: headerButtons.left
            anchors.rightMargin: Style.space(8)
            anchors.verticalCenter: parent.verticalCenter
            textFormat: Text.PlainText
            text: strings.t("panel.title")
            color: root.foreground
            font.family: Style.font.family
            font.pixelSize: Style.font.title
            font.bold: true
            elide: Text.ElideRight
          }

          Row {
            id: headerButtons
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            spacing: root.smallGap

            IconButton {
              glyph: root.appState.loopPlaylist ? "󰑖" : "󰑗"
              lit: root.appState.loopPlaylist === true
              onTriggered: root.toggleLoop()
              onHoverChanged: function(hovered) {
                root.noteHover(strings.t(root.appState.loopPlaylist ? "action.loopOn" : "action.loopOff"), hovered)
              }
            }
            IconButton {
              glyph: "󰑓"
              onTriggered: root.rescan()
              onHoverChanged: function(hovered) { root.noteHover(strings.t("action.reload"), hovered) }
            }
            IconButton {
              glyph: "󰉋"
              interactive: root.libraryDir !== ""
              onTriggered: root.openLibrary()
              onHoverChanged: function(hovered) { root.noteHover(strings.t("action.folder"), hovered) }
            }
            IconButton {
              glyph: "󰅖"
              onTriggered: root.collapsePicker()
              onHoverChanged: function(hovered) { root.noteHover(strings.t("action.close"), hovered) }
            }
          }
        }

        // Search bar: paste a YouTube link, or type for suggestions and live
        // YouTube search results.
        Item {
          width: parent.width
          height: root.searchHeight

          TextField {
            id: searchField
            anchors.left: parent.left
            anchors.right: searchClear.visible ? searchClear.left : searchPaste.left
            anchors.rightMargin: Style.space(4)
            anchors.verticalCenter: parent.verticalCenter
            height: root.searchHeight
            placeholderText: strings.t("search.placeholder")
            foreground: root.foreground
            accent: root.accent
            font.pixelSize: Style.font.body
            horizontalPadding: Style.space(8)
            verticalPadding: Style.space(5)
            selectByMouse: true

            onTextChanged: {
              if (text.length > 400) {
                text = text.slice(0, 400)
                return
              }
              if (text !== root.searchText) {
                root.searchText = text
                root.onSearchTextChanged()
              }
            }
            Keys.onEscapePressed: function(event) {
              event.accepted = true
              root.collapsePicker()
            }
            Keys.onReturnPressed: function(event) {
              event.accepted = true
              root.activateSelectedRow()
            }
            Keys.onEnterPressed: function(event) {
              event.accepted = true
              root.activateSelectedRow()
            }
            Keys.onUpPressed: function(event) {
              event.accepted = true
              root.moveSelection(-1)
            }
            Keys.onDownPressed: function(event) {
              event.accepted = true
              root.moveSelection(1)
            }
          }

          IconButton {
            id: searchClear
            visible: root.searchText !== ""
            anchors.right: searchPaste.left
            anchors.rightMargin: root.smallGap
            anchors.verticalCenter: parent.verticalCenter
            glyph: "󰅖"
            onTriggered: root.clearSearch()
            onHoverChanged: function(hovered) { root.noteHover(strings.t("action.clearSearch"), hovered) }
          }

          IconButton {
            id: searchPaste
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            glyph: "󰆒"
            onTriggered: root.pasteClipboard()
            onHoverChanged: function(hovered) { root.noteHover(strings.t("action.paste"), hovered) }
          }
        }

        // Playlist chips
        ListView {
          id: chipList
          visible: root.chipsVisible
          width: parent.width
          height: root.chipsVisible ? root.chipHeight : 0
          orientation: ListView.Horizontal
          spacing: Style.space(4)
          clip: true
          boundsBehavior: Flickable.StopAtBounds
          model: root.playlistList

          WheelHandler {
            acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
            onWheel: function(event) {
              var delta = event.angleDelta.y !== 0 ? event.angleDelta.y : event.angleDelta.x
              var maxX = Math.max(0, chipList.contentWidth - chipList.width)
              chipList.contentX = Math.max(0, Math.min(maxX, chipList.contentX - delta * 0.5))
              event.accepted = true
            }
          }

          delegate: Rectangle {
            id: chip
            required property int index
            required property var modelData
            readonly property bool chosen: String(modelData.id) === String(root.browsePlaylistId)
            readonly property string label: root.playlistDisplayName(modelData)
            readonly property bool youtubeChip: String(modelData.id || "").indexOf("ytpl:") === 0

            width: Math.min(Style.space(170), chipMetrics.advanceWidth + Style.space(16))
            height: root.chipHeight
            radius: Style.cornerRadius
            color: chosen ? root.selectedBg : (chipMouse.containsMouse ? root.hoverBg : "transparent")

            TextMetrics {
              id: chipMetrics
              font.family: Style.font.family
              font.pixelSize: Style.font.caption
              text: chip.label
            }

            Text {
              anchors.centerIn: parent
              width: parent.width - Style.space(12)
              textFormat: Text.PlainText
              text: chip.label
              color: chip.chosen ? root.accent : root.foreground
              opacity: chip.chosen ? 1 : 0.82
              font.family: Style.font.family
              font.pixelSize: Style.font.caption
              elide: Text.ElideRight
              horizontalAlignment: Text.AlignHCenter
            }

            MouseArea {
              id: chipMouse
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: function(mouse) {
                if (mouse.button === Qt.RightButton) {
                  if (chip.youtubeChip) root.forgetYoutubePlaylist(chip.modelData)
                  return
                }
                root.browsePlaylistId = String(chip.modelData.id)
                root.hoverHint = ""
                Qt.callLater(function() { root.prefetchVisibleRows() })
              }
            }
          }
        }

        // Playlist videos, recent YouTube links, live history suggestions or
        // YouTube search results.
        Item {
          width: parent.width
          height: root.listHeight

          ListView {
            id: resultList
            visible: root.visibleRows.length > 0
            anchors.fill: parent
            clip: true
            model: root.visibleRows
            spacing: root.smallGap
            boundsBehavior: Flickable.StopAtBounds

            delegate: Rectangle {
              id: resultRow
              required property int index
              required property var modelData
              readonly property string rowKind: String(modelData.rowKind || "entry")
              readonly property bool actionable: root.rowActionable(modelData)
              readonly property bool selected: root.selectedRow === index && actionable
              readonly property bool accentRow: root.rowAccent(modelData)
              readonly property string glyphText: root.rowGlyph(modelData)

              width: resultList.width
              height: root.rowHeight
              radius: Style.cornerRadius
              color: selected ? root.selectedBg : (rowMouse.containsMouse && actionable ? root.hoverBg : "transparent")
              opacity: actionable ? 1 : 0.72

              Text {
                id: resultGlyph
                visible: resultRow.rowKind !== "status" && resultRow.glyphText !== ""
                anchors.left: parent.left
                anchors.leftMargin: Style.space(8)
                anchors.verticalCenter: parent.verticalCenter
                width: Style.space(16)
                textFormat: Text.PlainText
                text: resultRow.glyphText
                color: resultRow.accentRow ? root.accent : root.foreground
                opacity: resultRow.accentRow ? 1 : 0.75
                font.family: Style.font.family
                font.pixelSize: Style.font.caption
                horizontalAlignment: Text.AlignHCenter
              }

              Column {
                visible: resultRow.rowKind !== "status"
                anchors.left: resultGlyph.visible ? resultGlyph.right : parent.left
                anchors.leftMargin: resultGlyph.visible ? Style.space(6) : Style.space(10)
                anchors.right: parent.right
                anchors.rightMargin: Style.space(10)
                anchors.verticalCenter: parent.verticalCenter
                spacing: 1

                Text {
                  width: parent.width
                  textFormat: Text.PlainText
                  text: root.rowTitle(resultRow.modelData)
                  color: resultRow.accentRow ? root.accent : root.foreground
                  font.family: Style.font.family
                  font.pixelSize: Style.font.body
                  elide: Text.ElideRight
                }
                Text {
                  width: parent.width
                  visible: text !== ""
                  textFormat: Text.PlainText
                  text: root.rowSubtitle(resultRow.modelData)
                  color: root.foreground
                  opacity: 0.6
                  font.family: Style.font.family
                  font.pixelSize: Style.font.caption
                  elide: Text.ElideRight
                }
              }

              Text {
                visible: resultRow.rowKind === "status"
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: Style.space(10)
                anchors.rightMargin: Style.space(10)
                anchors.verticalCenter: parent.verticalCenter
                horizontalAlignment: Text.AlignHCenter
                textFormat: Text.PlainText
                text: root.rowTitle(resultRow.modelData)
                color: resultRow.modelData && resultRow.modelData.error ? Commons.Color.urgent : root.foreground
                opacity: 0.75
                font.family: Style.font.family
                font.pixelSize: Style.font.bodySmall
                elide: Text.ElideRight
              }

              MouseArea {
                id: rowMouse
                anchors.fill: parent
                hoverEnabled: true
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                cursorShape: resultRow.actionable ? Qt.PointingHandCursor : Qt.ArrowCursor
                onContainsMouseChanged: {
                  if (containsMouse && resultRow.actionable) {
                    root.selectedRow = resultRow.index
                    root.prefetchOnHover(root.rowVideoId(resultRow.modelData))
                  }
                }
                onClicked: function(mouse) {
                  if (!resultRow.actionable) return
                  if (mouse.button === Qt.RightButton) {
                    if (resultRow.rowKind === "history" && resultRow.modelData.entry) {
                      root.removeHistoryEntry(String(resultRow.modelData.entry.id || ""))
                    }
                    return
                  }
                  root.selectedRow = resultRow.index
                  root.activateRow(resultRow.index)
                }
              }
            }
          }

          Column {
            visible: root.emptyListVisible
            anchors.centerIn: parent
            width: parent.width - Style.space(12)
            spacing: Style.space(4)

            Text {
              width: parent.width
              horizontalAlignment: Text.AlignHCenter
              textFormat: Text.PlainText
              text: strings.t("status.emptyTitle")
              color: root.foreground
              font.family: Style.font.family
              font.pixelSize: Style.font.body
              font.bold: true
            }
            Text {
              width: parent.width
              horizontalAlignment: Text.AlignHCenter
              wrapMode: Text.WordWrap
              textFormat: Text.PlainText
              text: strings.t("status.emptyBody")
              color: root.foreground
              opacity: 0.7
              font.family: Style.font.family
              font.pixelSize: Style.font.caption
            }
          }

          Text {
            visible: root.scanningListVisible
            anchors.centerIn: parent
            textFormat: Text.PlainText
            text: strings.t("status.scanning")
            color: root.foreground
            opacity: 0.7
            font.family: Style.font.family
            font.pixelSize: Style.font.body
          }
        }

        // Footer hint / status
        Item {
          width: parent.width
          height: root.footerHeight

          Text {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            textFormat: Text.PlainText
            text: root.footerText
            color: (root.noteIsError || (root.queryText !== "" && (root.searchError !== "" || root.linkError !== "")))
              ? Commons.Color.urgent
              : (root.note !== "" || root.streamStarting || root.loadingPlaylist || root.linkPending || root.linkError !== "")
                ? root.accent : root.foreground
            opacity: (root.note !== "" || root.streamStarting || root.linkError !== "" || root.queryText !== "") ? 1 : 0.55
            font.family: Style.font.family
            font.pixelSize: Style.font.caption
            elide: Text.ElideRight
          }
        }
      }
    }

    // ---------------------------------------------------------------- pill bar
    BorderSurface {
      id: pill

      anchors.right: parent.right
      anchors.bottom: parent.bottom
      width: root.pillWidth
      height: root.pillHeight
      radius: Style.cornerRadius
      color: root.background
      borderSpec: root.borderSpec

      Row {
        anchors.left: parent.left
        anchors.leftMargin: root.pillPad
        anchors.verticalCenter: parent.verticalCenter
        spacing: root.smallGap

        Text {
          width: root.pillIconWidth
          height: root.iconButtonWidth
          horizontalAlignment: Text.AlignHCenter
          verticalAlignment: Text.AlignVCenter
          textFormat: Text.PlainText
          text: "󰈯"
          color: root.foreground
          opacity: 0.7
          font.family: Style.font.family
          font.pixelSize: Style.font.icon
        }

        IconButton {
          glyph: (root.uiPaused || String(root.appState.video || "") === "") ? "󰐊" : "󰏤"
          onTriggered: root.togglePause()
        }

        IconButton {
          glyph: root.rtl ? "󰒭" : "󰒮"
          interactive: root.currentVideos.length > 1
          onTriggered: root.stepVideo(-1)
        }

        IconButton {
          glyph: root.rtl ? "󰒮" : "󰒭"
          interactive: root.currentVideos.length > 1
          onTriggered: root.stepVideo(1)
        }

        Item {
          id: titleArea
          width: root.pillTitleWidth
          height: root.iconButtonWidth

          Rectangle {
            anchors.fill: parent
            radius: Style.cornerRadius
            color: titleMouse.containsMouse ? root.hoverBg : "transparent"
          }

          Text {
            anchors.left: parent.left
            anchors.leftMargin: Style.space(4)
            anchors.right: titleChevron.left
            anchors.rightMargin: Style.space(2)
            anchors.verticalCenter: parent.verticalCenter
            textFormat: Text.PlainText
            text: root.pillTitle
            color: root.streamStarting ? root.accent : root.foreground
            font.family: Style.font.family
            font.pixelSize: Style.font.body
            elide: Text.ElideRight
          }

          Text {
            id: titleChevron
            anchors.right: parent.right
            anchors.rightMargin: Style.space(4)
            anchors.verticalCenter: parent.verticalCenter
            textFormat: Text.PlainText
            text: "󰅃"
            color: root.foreground
            opacity: 0.65
            font.family: Style.font.family
            font.pixelSize: Style.font.caption
          }

          MouseArea {
            id: titleMouse
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: root.openPicker()
          }
        }

        IconButton {
          glyph: root.appState.muted ? "󰝟" : "󰕾"
          lit: root.appState.muted !== true
          interactive: String(root.appState.video || "") !== ""
          onTriggered: root.toggleMute()
        }

        IconButton {
          glyph: "󰐥"
          onTriggered: root.disableFeature()
        }
      }
    }
  }
}
