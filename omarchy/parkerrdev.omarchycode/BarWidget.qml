import QtQuick
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "Usage.js" as Usage

BarWidget {
  id: root
  moduleName: "parkerrdev.omarchycode"
  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight
  readonly property string home: Quickshell.env("HOME")
  readonly property string app: home + "/.local/bin/omarchycode"
  property var files: []
  property bool popupOpen: false
  property bool pending: false
  property var providers: []
  readonly property var peak: Usage.highest(providers)
  function close() { popupOpen = false }
  function refresh() {
    if (reader.running) pending = true
    else reader.running = true
  }
  onProvidersChanged: {
    expiry.stop()
    const delay = Usage.refreshAfter(providers, Date.now())
    if (delay !== null) {
      expiry.interval = delay
      expiry.start()
    }
  }
  Timer { id: expiry; onTriggered: root.refresh() }
  Component.onCompleted: refresh()
  Translations { id: strings; directory: Qt.resolvedUrl("i18n") }

  Process {
    id: reader
    command: [root.app, "panel"]
    stdout: StdioCollector {
      onStreamFinished: {
        const data = Usage.panel(text)
        root.providers = data.profiles
        if (JSON.stringify(root.files) !== JSON.stringify(data.files)) root.files = data.files
      }
    }
    onExited: function(code) {
      if (code !== 0) root.providers = null
      if (root.pending) {
        root.pending = false
        Qt.callLater(root.refresh)
      }
    }
  }

  Instantiator {
    model: root.files
    delegate: FileView {
      required property string modelData
      path: modelData
      preload: false
      watchChanges: true
      printErrors: false
      onFileChanged: root.refresh()
    }
  }

  FileView {
    id: mark
    path: root.home + "/.local/share/icons/hicolor/scalable/apps/omarchycode.svg"
    watchChanges: true
    printErrors: false
    onFileChanged: reload()
  }

  WidgetButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    labelVisible: false
    hasVisualContent: true
    fixedWidth: vertical ? -1 : badge.implicitWidth + Style.space(16)
    fixedHeight: vertical ? badge.implicitHeight + Style.space(12) : -1
    Grid {
      id: badge
      anchors.centerIn: parent
      columns: button.vertical ? 1 : 2
      spacing: Style.space(6)
      horizontalItemAlignment: Grid.AlignHCenter
      verticalItemAlignment: Grid.AlignVCenter
      Image {
        readonly property string svg: mark.text()
        width: Style.space(17)
        height: width
        sourceSize.width: width * 2
        sourceSize.height: height * 2
        source: svg.length ? "data:image/svg+xml," + encodeURIComponent(svg) : ""
      }
      Text {
        visible: root.peak !== null
        text: visible ? Commons.I18n.formatNumber(root.peak, 0) + "%" : ""
        color: button.foreground
        font.family: button.fontFamily
        font.pixelSize: button.fontSize
        textFormat: Text.PlainText
      }
    }
    tooltipText: strings.t("usage")
    onPressed: function(mouseButton) {
      if (mouseButton === Qt.RightButton) {
        root.close()
        Quickshell.execDetached([root.app, "open"])
      } else {
        root.popupOpen = !root.popupOpen
        if (root.popupOpen) root.refresh()
      }
    }
  }

  PopupCard {
    id: popup
    anchorItem: root
    bar: root.bar
    owner: root
    open: root.popupOpen
    contentWidth: popup.fittedContentWidth(Style.space(390))
    contentHeight: popup.fittedContentHeight(column.implicitHeight, Style.space(560))

    Flickable {
      anchors.fill: parent
      clip: true
      contentHeight: column.implicitHeight
      Column {
        id: column
        width: parent.width
        spacing: Style.space(12)
        component LabelText: Text {
          width: parent.width
          color: Commons.Color.popups.text
          font.family: Style.font.family
          font.pixelSize: Style.font.body
          textFormat: Text.PlainText
          wrapMode: Text.Wrap
        }
        LabelText {
          text: strings.t("open") + "  ↗"
          font.bold: true
          TapHandler { onTapped: { root.close(); Quickshell.execDetached([root.app,"open"]) } }
        }
        LabelText { visible: root.providers === null; text: strings.t("error") }
        Repeater {
          model: root.providers || []
          delegate: Column {
            required property var modelData
            width: column.width
            spacing: Style.space(3)
            LabelText { text: modelData.name; font.bold: true }
            LabelText { text: modelData.usage || strings.t("unavailable") }
            LabelText { text: modelData.reset; visible: text.length > 0; opacity: 0.8 }
          }
        }
      }
    }
  }
}
