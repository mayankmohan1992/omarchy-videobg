import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// Top-bar switch for the video background. Left click turns the wallpaper
// video on or off; right click opens the picker. State comes from the same
// state.json the overlay writes, so the icon is right after a shell restart
// and stays in sync when the panel or IPC changes it.
BarWidget {
  id: root
  moduleName: "mayank.videobg"

  readonly property string home: Quickshell.env("HOME") || ""
  readonly property string stateHome: Quickshell.env("XDG_STATE_HOME") || (root.home + "/.local/state")
  readonly property string statePath: root.stateHome + "/omarchy/videobg/state.json"
  property var videoState: ({})
  readonly property bool backgroundOn: root.videoState.enabled === true
  readonly property bool backgroundPaused: root.videoState.paused === true

  // BarIconButton follows the bar's vertical/horizontal slot sizing.
  readonly property bool verticalLayout: root.vertical === true

  visible: true
  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight

  Commons.Translations {
    id: strings
    directory: Qt.resolvedUrl("i18n")
  }

  function parse(raw) {
    try {
      var data = JSON.parse(String(raw || "{}"))
      return data && typeof data === "object" && !Array.isArray(data) ? data : ({})
    } catch (e) {
      return ({})
    }
  }

  function run(command) {
    if (root.bar && typeof root.bar.run === "function") root.bar.run(command)
    else Quickshell.execDetached(["bash", "-lc", command])
  }

  function toggleBackground() {
    root.run("omarchy-shell videobg toggle")
  }

  function openPicker() {
    root.run("omarchy-shell videobg show")
  }

  function togglePaused() {
    root.run("omarchy-shell videobg " + (root.backgroundPaused ? "resume" : "pause"))
  }

  FileView {
    id: stateFile
    path: root.statePath
    watchChanges: true
    printErrors: false
    onLoaded: root.videoState = root.parse(text())
    onFileChanged: reload()
    onLoadFailed: root.videoState = ({})
  }

  // state.json is replaced atomically (new inode), which can drop the file
  // watch; a cheap poll keeps the icon honest after panel/IPC changes.
  Timer {
    interval: 1500
    running: true
    repeat: true
    triggeredOnStart: true
    onTriggered: stateFile.reload()
  }

  BarIconButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    text: "\u{F022F}"
    slotSize: Style.bar.iconSlot
    fontSize: Style.bar.iconFont
    active: root.backgroundOn
    activeColor: Commons.Color.accent
    tooltipText: !root.backgroundOn
      ? strings.t("bar.tooltipOff")
      : (root.backgroundPaused ? strings.t("bar.tooltipPaused") : strings.t("bar.tooltipOn"))
    onPressed: function(buttonCode) {
      if (buttonCode === Qt.RightButton) root.openPicker()
      else if (buttonCode === Qt.MiddleButton) root.togglePaused()
      else root.toggleBackground()
    }
  }
}
