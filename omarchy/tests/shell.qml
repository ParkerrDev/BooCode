import QtQuick
import Quickshell
import qs.Commons
import qs.Commons as Commons
ShellRoot {
  id: main
  property var widget
  QtObject {
    id: demoBar
    property string position: "top"
    property real barSize: Style.bar.sizeHorizontal
    property bool vertical: false
    property color foreground: Commons.Color.foreground
    property color barForeground: Commons.Color.foreground
    property color urgent: Commons.Color.urgent
    property string fontFamily: Style.font.family
    property bool foregroundAnimationEnabled: false
    property var activePopout: null
    function requestPopout(owner) { activePopout = owner }
    function releasePopout(owner) { activePopout = null }
    function hideTooltip(owner) {}
    function showTooltip(owner, text) {}
  }
  PanelWindow {
    anchors { top: true; left: true; right: true }
    implicitHeight: Style.bar.sizeHorizontal
    color: "#050505"
    Item {
      id: holder
      anchors.centerIn: parent
      width: 80
      height: parent.height
    }
    Component.onCompleted: {
      var c = Qt.createComponent(Qt.resolvedUrl("demo/BarWidget.qml"))
      if (c.status !== Component.Ready) { console.log(c.errorString()); Qt.quit(); return }
      main.widget = c.createObject(holder, {height: Style.bar.sizeHorizontal, bar: demoBar})
    }
  }
  Timer { interval: 900; running: true; onTriggered: { main.widget.open(); console.log("panel ready") } }
}
