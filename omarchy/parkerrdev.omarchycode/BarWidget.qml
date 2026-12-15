// Adapted from Omarchy Agents Panel.qml. See LICENSE.omarchy.
import QtQuick
import QtQuick.Controls
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "Usage.js" as Usage

Panel {
  id: root
  moduleName: "parkerrdev.omarchycode"
  implicitWidth: button.implicitWidth
  implicitHeight: button.implicitHeight
  readonly property string home: Quickshell.env("HOME")
  readonly property string app: home + "/.local/bin/tasto"
  property var files: []
  ipcTarget: moduleName
  readonly property color foreground: bar ? bar.foreground : Commons.Color.foreground
  readonly property color urgent: bar ? bar.urgent : Commons.Color.urgent
  readonly property color dim: Qt.darker(foreground, 1.55)
  readonly property color surface: Commons.Color.popups.background
  readonly property color track: Style.selectedFillFor(foreground, Commons.Color.accent)
  readonly property string fontFamily: bar ? bar.fontFamily : Style.font.family
  property double nowMs: Date.now()
  property string resetName: ""
  property string statusKey: ""
  property var offer: null
  property bool confirming: false
  property bool discarded: false
  property bool updateFailed: false
  readonly property bool busy: redeem.running || refreshLimits.running
  function clamp(n, lo, hi) { return Math.max(lo, Math.min(hi, n)) }
  function number(n) { return Commons.I18n.formatNumber(n) }
  function duration(end) { return Usage.duration(end, nowMs, root.number) }
  function summary() {
    const n = Usage.total(providers, nowMs)
    const count = providers ? providers.length : 0
    if (refreshLimits.running && !confirming) return strings.t("refreshing")
    if (updateFailed) return strings.t("refreshError")
    if (n === null) return strings.tn("providers", count).arg(number(count))
    const unit = n >= 1e9 ? 3 : n >= 1e6 ? 2 : n >= 1e3 ? 1 : 0
    const value = Commons.I18n.formatNumber(n / Math.pow(1000, unit), unit ? 1 : 0)
    return strings.t("tokens").arg(value + ["","K","M","B"][unit])
  }
  function launch(args) {
    close()
    Quickshell.execDetached([app].concat(args))
  }
  function reveal(control) {
    if (panel.loadedContent && control.activeFocus) panel.loadedContent.reveal(control)
  }
  onOpenedChanged: {
    offer = null
    if (!opened) {
      discarded = true
      if (!confirming) statusKey = ""
    } else {
      nowMs = Date.now()
      refresh()
    }
  }
  Timer {
    running: root.opened
    interval: 30000
    repeat: true
    onTriggered: root.nowMs = Date.now()
  }
  function requestReset(name, proof) {
    if (busy || !opened) return
    discarded = false
    resetName = name
    confirming = !!proof
    offer = null
    statusKey = confirming ? "redeeming" : "checking"
    redeem.command = [app, "reset-credit", name].concat(proof ? ["--confirm", proof] : [])
    redeem.running = true
  }
  Process {
    id: redeem
    stdout: StdioCollector {
      onStreamFinished: {
        if (root.discarded && !root.confirming) return
        const result = Usage.resetResult(text, root.confirming)
        if (result.outcome === "review") {
          root.statusKey = ""
          root.offer = result
        } else {
          root.statusKey = result.outcome === "reset" ? "done" :
              result.outcome === "unavailable" ? "unavailableCredit" : result.outcome
          if (root.confirming) root.updateLimits(["codex"])
        }
      }
    }
  }
  function updateLimits(ids) {
    if (refreshLimits.running || ids.length === 0) return
    updateFailed = false
    refreshLimits.command = ["omarchy-agent-usage-update", "--force", "--limits-only"].concat(ids)
    refreshLimits.running = true
  }
  function refreshNow() {
    if (busy) return
    statusKey = ""
    confirming = false
    const ids = []
    for (const row of providers || []) {
      if (Usage.logo(row.icon, false) && ids.indexOf(row.icon) < 0) ids.push(row.icon)
    }
    refresh()
    updateLimits(ids)
  }
  Process {
    id: refreshLimits
    onExited: function(code) { root.updateFailed = code !== 0; root.refresh(); root.confirming = false }
  }
  property bool pending: false
  property var providers: []
  readonly property var peak: Usage.highest(providers)
  function refresh() {
    root.nowMs = Date.now()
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
      if (mouseButton === Qt.RightButton) root.launch(["open"])
      else if (mouseButton === Qt.MiddleButton) root.refreshNow()
      else root.toggle()
    }
  }

  KeyboardPanel {
    id: panel
    anchorItem: button
    bar: root.bar
    owner: root
    open: root.opened
    focusTarget: panel.loadedContent
    contentWidth: panel.fittedContentWidth(Style.space(380))
    contentHeight: panel.fittedContentHeight(panel.loadedContentHeight, Style.space(860))
    content: Item {
      id: content
      anchors.fill: parent
      implicitHeight: Math.max(column.implicitHeight, root.offer ? Style.space(240 + 20 * Math.ceil(root.offer.account.length / 25)) : 0)
      function reveal(control) {
        const y = control.mapToItem(column, 0, 0).y
        const margin = Style.space(16)
        const minY = y + control.height + margin - scroll.height
        const next = root.clamp(scroll.contentY, minY, y - margin)
        scroll.contentY = root.clamp(next, 0, Math.max(0, column.height - scroll.height))
      }
      Keys.onPressed: function(event) {
        if (root.offer) {
          if (!event.isAutoRepeat) dialog.handleKey(event)
          event.accepted = true
          return
        }
        if (event.key === Qt.Key_Escape) root.close()
        else if (event.key === Qt.Key_R) root.refreshNow()
        else if (event.key === Qt.Key_Down || event.key === Qt.Key_Up)
          scroll.contentY = root.clamp(scroll.contentY + (event.key === Qt.Key_Down ? 1 : -1) * Style.space(60), 0, Math.max(0, scroll.contentHeight-scroll.height))
        else return
        event.accepted = true
      }
      Flickable {
        id: scroll
        anchors.fill: parent
        enabled: !root.offer
        clip: true
        contentHeight: column.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
        Column {
          id: column
          width: parent.width
          spacing: Style.space(16)
          PanelHero {
            title: "BooCode"
            meta: root.summary()
            foreground: root.foreground
            fontFamily: root.fontFamily
            iconComponent: Item {
              implicitWidth: Style.font.display
              implicitHeight: implicitWidth
              Image {
                anchors.fill: parent
                sourceSize: Qt.size(width * 2, height * 2)
                source: mark.text().length ? "data:image/svg+xml," + encodeURIComponent(mark.text()) : ""
              }
              TapHandler { onTapped: root.launch(["open"]) }
              HoverHandler { cursorShape: Qt.PointingHandCursor }
              Accessible.name: strings.t("open")
            }
            trailingControl: Row {
              spacing: Style.space(6)
              HeaderAction {
                glyph: ""
                tooltip: strings.t("refresh")
                enabled: !root.busy
                opacity: enabled ? 1 : 0.5
                onClicked: root.refreshNow()
                Accessible.name: tooltip
              }
              HeaderAction {
                glyph: "󰐕"
                tooltip: strings.t("settings")
                onClicked: root.launch(["agents"])
                Accessible.name: tooltip
              }
            }
          }
          LabelText {
            visible: !root.providers || !root.providers.length
            text: strings.t(root.providers ? "empty" : "error")
          }
          Repeater {
            model: root.providers || []
            delegate: ProviderSection { width: column.width }
          }
        }
      }
      ConfirmDialog {
        id: dialog
        anchors.fill: parent
        opened: !!root.offer
        onOpenedChanged: if (opened) { selectedIndex = 0; content.forceActiveFocus() }
        foreground: root.foreground
        background: Qt.rgba(root.surface.r, root.surface.g, root.surface.b, 1)
        fontFamily: root.fontFamily
        message: {
          const offer = root.offer
          if (!offer) return ""
          const account = offer.account.replace(/(\S{23})(?=\S)/g, "$1\u200b")
          const review = strings.t("review").arg(root.number(offer.available)).arg(account)
          const expiry = root.duration(offer.expires)
          return expiry ? review + "\n" + strings.t("expires").arg(expiry) : review
        }
        confirmText: strings.t("confirm")
        onCanceled: root.offer = null
        onConfirmed: if (root.offer) root.requestReset(root.resetName, root.offer.review)
      }
    }
  }

  component HeaderAction: HeroButton {
    activeFocusOnTab: true
    hasCursor: activeFocus
    onActiveFocusChanged: root.reveal(this)
    Keys.onReturnPressed: clicked()
    Keys.onEnterPressed: clicked()
    Keys.onSpacePressed: clicked()
  }

  component ProviderAction: PanelActionButton {
    focusable: true
    onActiveFocusChanged: root.reveal(this)
  }

  component LabelText: Text {
    textFormat: Text.PlainText
    color: root.foreground
    font.family: root.fontFamily
    font.pixelSize: Style.font.bodySmall
    elide: Text.ElideRight
  }

  component ProviderSection: Column {
    id: section
    required property var modelData
    readonly property var profile: modelData
    readonly property bool message: root.resetName === profile.name && root.statusKey.length > 0
    spacing: Style.space(16)
    PanelSeparator { foreground: root.foreground }
    Item {
      width: parent.width
      implicitHeight: Math.max(Style.font.heading, name.implicitHeight)
      Item {
        id: logo
        width: Style.font.heading
        height: width
        anchors.verticalCenter: parent.verticalCenter
        Image {
          id: providerMark
          anchors.fill: parent
          readonly property string file: Usage.logo(section.profile.icon, Util.luminance(root.surface) >= 0.5)
          source: file ? "file://" + (Quickshell.env("OMARCHY_PATH") || "/usr/share/omarchy") + "/shell/plugins/agents/assets/" + file : ""
          sourceSize: Qt.size(width * 2, height * 2)
          fillMode: Image.PreserveAspectFit
        }
        LabelText {
          visible: providerMark.status !== Image.Ready
          anchors.centerIn: parent
          text: section.profile.icon === "bs" ? "" : "󱚣"
          font.pixelSize: Style.font.heading
        }
      }
      LabelText {
        id: name
        anchors.left: logo.right
        anchors.leftMargin: Style.space(10)
        anchors.verticalCenter: parent.verticalCenter
        width: Math.min(implicitWidth, Math.max(0, parent.width - actions.width - logo.width - Style.space(26)))
        text: section.profile.name
        font.bold: true
        font.pixelSize: Style.font.body
      }
      LabelText {
        anchors.left: name.right
        anchors.leftMargin: Style.space(8)
        anchors.right: actions.left
        anchors.rightMargin: Style.space(8)
        anchors.verticalCenter: parent.verticalCenter
        font.pixelSize: Style.font.caption
        color: root.dim
        text: section.profile.tier
      }
      Row {
        id: actions
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        spacing: Style.space(5)
        ProviderAction {
          visible: section.profile.canReset
          iconText: "󰑓"
          tooltipText: strings.t("reset")
          enabled: !root.busy
          onClicked: root.requestReset(section.profile.name, "")
          Accessible.name: tooltipText
        }
        ProviderAction {
          iconText: "󰞷"
          tooltipText: strings.t("launch").arg(Usage.plain(section.profile.name))
          onClicked: root.launch(["agents", section.profile.name])
          Accessible.name: tooltipText
        }
      }
    }
    Repeater {
      model: section.profile.windows
      delegate: CompactLimit { width: section.width }
    }
    LabelText {
      width: parent.width
      visible: section.message || !!section.profile.credits || !section.profile.windows.length
      color: root.dim
      wrapMode: Text.Wrap
      text: {
        if (section.message) return strings.t(root.statusKey)
        const credit = section.profile.credits
        if (credit) {
          const expiry = root.duration(credit.end)
          return credit.label + (expiry ? " · " + strings.t("expires").arg(expiry) : "")
        }
        const label = section.profile.usage
        if (label === "Stale") return strings.t("stale")
        if (label === "No reading") return strings.t("missing")
        return label || strings.t("unavailable")
      }
    }
  }

  component CompactLimit: Item {
    id: compact
    required property var modelData
    readonly property string remaining: root.duration(modelData.end)
    implicitHeight: Math.max(compactTitle.implicitHeight, compactValue.implicitHeight)
    HoverHandler { id: hover }
    PanelToolTip {
      visible: hover.hovered
      text: {
        const row = compact.modelData
        const lines = [row.used === null ? Usage.plain(row.title) :
                       strings.t("used").arg(Usage.plain(row.title)).arg(root.number(row.used)).arg(root.number(100 - row.used))]
        for (const tick of row.markers)
          lines.push(strings.t("used").arg(Usage.plain(tick.title)).arg(root.number(Math.round(tick.percent * 100))).arg(root.number(100 - Math.round(tick.percent * 100))))
        return lines.join("\n")
      }
    }
    LabelText {
      id: compactTitle
      width: parent.width * 0.34
      anchors.verticalCenter: parent.verticalCenter
      text: compact.modelData.title
    }
    Meter {
      visible: compact.modelData.used !== null
      anchors.left: compactTitle.right
      anchors.right: compactValue.left
      anchors.rightMargin: Style.space(20)
      anchors.verticalCenter: parent.verticalCenter
      value: compact.modelData.used / 100
      alarming: value >= 0.9
      markers: compact.modelData.markers
    }
    TextMetrics {
      id: metrics
      font.family: root.fontFamily
      font.pixelSize: Style.font.bodySmall
      text: "00h 00m"
    }
    LabelText {
      id: compactValue
      width: Math.ceil(metrics.advanceWidth)
      anchors.right: parent.right
      anchors.verticalCenter: parent.verticalCenter
      horizontalAlignment: Text.AlignRight
      text: hover.hovered || !compact.remaining ?
          (compact.modelData.used === null ? compact.remaining : root.number(compact.modelData.used) + "%") : compact.remaining
      color: root.dim
    }
  }

  component Meter: Item {
    id: meter
    property real value: -1
    property bool alarming: false
    property real thickness: Math.max(Style.space(4), Math.round(Style.spacing.controlHeight * 0.14))

    property var markers: []

    implicitHeight: thickness

    Rectangle {
      id: meterTrack
      anchors.fill: parent
      radius: height / 2
      color: root.track
    }

    Rectangle {
      anchors.left: meterTrack.left
      anchors.verticalCenter: meterTrack.verticalCenter
      height: meterTrack.height
      radius: meterTrack.radius
      width: meterTrack.width * root.clamp(meter.value, 0, 1)
      color: meter.alarming ? root.urgent : root.foreground

      Behavior on width {
        NumberAnimation { duration: Style.duration(160); easing.type: Easing.OutCubic }
      }
    }

    Repeater {
      model: meter.markers

      Rectangle {
        required property var modelData
        width: Math.max(2, Math.round(meter.thickness * 0.5))
        height: meter.thickness * 2.5
        radius: width / 2
        anchors.verticalCenter: meterTrack.verticalCenter
        readonly property real along: root.clamp(meterTrack.width * root.clamp(Number(modelData.percent), 0, 1) - width / 2, 0, meterTrack.width - width)
        x: LayoutMirroring.enabled ? meterTrack.width - width - along : along
        color: meter.alarming ? root.urgent : root.foreground
      }
    }
  }
}
