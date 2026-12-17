import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.ksysguard.faces as Faces
import org.kde.plasma.workspace.dbus as DBus

Faces.SensorFace {
    id: root
    property var rows: []
    property bool online: false
    property bool waiting: false
    function send(method, args, callback) {
        DBus.SessionBus.asyncCall({
            service: "@BUS@", path: "/org/guesthouse/Windows",
            iface: "org.guesthouse.Windows", member: method, arguments: args
        }, callback, function() {
            root.waiting = false
            root.online = false
            root.rows = []
        })
    }
    function refresh() {
        if (waiting || !visible)
            return
        waiting = true
        send("List", [], function(reply) {
            root.waiting = false
            const next = JSON.parse(reply.value)
            root.online = true
            if (JSON.stringify(next) !== JSON.stringify(root.rows))
                root.rows = next
        })
    }
    // Send the snapshot tag back unchanged. The monitor validates it
    // against the current windows after the confirmation dialog closes.
    function request(tag, action) {
        send("Request", [tag, action], function(reply) { root.refresh() })
    }
    Timer {
        interval: 1500
        running: root.visible
        repeat: true
        triggeredOnStart: true
        onTriggered: root.refresh()
    }
    contentItem: ColumnLayout {
        anchors.margins: Kirigami.Units.smallSpacing
        spacing: Kirigami.Units.smallSpacing
        Kirigami.SearchField {
            id: search
            Layout.fillWidth: true
            placeholderText: "Search by program or Windows PID"
        }
        Controls.Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: "Windows apps · One row per process"
        }
        Controls.ScrollView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            ListView {
                id: list
                clip: true
                model: root.rows.filter(r => (r.exe + " " + r.pid).toLowerCase().includes(search.text.toLowerCase()))
                delegate: Controls.ItemDelegate {
                    required property var modelData
                    id: row
                    width: list.width
                    contentItem: RowLayout {
                        Kirigami.Icon {
                            source: ({"explorer.exe": "system-file-manager", "notepad.exe": "accessories-text-editor",
                                      "msedge.exe": "internet-web-browser", "taskmgr.exe": "utilities-system-monitor"})[row.modelData.exe.toLowerCase()] || "application-x-executable"
                        }
                        Controls.Label {
                            Layout.fillWidth: true
                            textFormat: Text.PlainText
                            elide: Text.ElideMiddle
                            text: row.modelData.exe
                        }
                        Controls.Label { text: "PID " + row.modelData.pid }
                        Controls.Label { text: row.modelData.count + (row.modelData.count === 1 ? " window" : " windows") }
                        Controls.Button {
                            text: "Close window"
                            onClicked: root.request(row.modelData.tag, "close")
                        }
                        Controls.Button {
                            text: "Force quit"
                            icon.name: "process-stop"
                            enabled: row.modelData.canEnd
                            onClicked: root.request(row.modelData.tag, "end")
                        }
                    }
                }
                Kirigami.PlaceholderMessage {
                    anchors.centerIn: parent
                    visible: list.count === 0
                    text: root.online ? "No results" : "Windows offline"
                }
            }
        }
    }
}
