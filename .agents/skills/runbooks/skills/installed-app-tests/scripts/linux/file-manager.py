"""A private FileManager1 service that records requests and opens no windows."""
import json
import os
from pathlib import Path
from gi.repository import Gio, GLib

profile = Path(os.environ["PROFILE"])
xml = """
<node><interface name="org.freedesktop.FileManager1">
  <method name="ShowItems">
    <arg type="as" direction="in"/><arg type="s" direction="in"/>
  </method>
</interface></node>
"""
interface = Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0]


def show_items(connection, sender, path, interface_name, method, params, invocation):
    uris, _ = params.unpack()
    with (profile / "file-manager.jsonl").open("a") as log:
        print(json.dumps({"method": method, "uris": uris}), file=log)
    invocation.return_value(None)


def register(connection, name):
    connection.register_object(
        "/org/freedesktop/FileManager1", interface, show_items, None, None
    )


def ready(connection, name):
    (profile / "filemanager-ready").touch()


Gio.bus_own_name(
    Gio.BusType.SESSION, "org.freedesktop.FileManager1", Gio.BusNameOwnerFlags.NONE,
    register, ready, None,
)
GLib.MainLoop().run()
