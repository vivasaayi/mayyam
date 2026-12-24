import json
import unittest
from collect import unit_files, reboot_packages, packages, listeners, services, containers, memory, section
from report import render


class InventoryTests(unittest.TestCase):
    def test_excludes_removed_packages_and_service_descriptions(self):
        self.assertEqual(packages("installed\tlibc6\t2.1\nconfig-files\told\t1"), [["libc6", "2.1"]])
        self.assertEqual(services("db.service loaded active running private text"),
                         [["db.service", "loaded", "active", "running"]])

    def test_unit_installation_is_independent_of_runtime(self):
        self.assertEqual(unit_files("db.service disabled enabled\nworker.service static -"),
                         [["db.service", "disabled"], ["worker.service", "static"]])
        self.assertEqual(reboot_packages("libc6\nlibc6\nlinux-base\n"), [["libc6"], ["linux-base"]])

    def test_socket_scope_is_not_a_reachability_claim(self):
        rows = listeners("tcp LISTEN 0 32 127.0.0.1:80 *:*\n"
                         "udp UNCONN 0 0 [::]:53 *:*\n"
                         "tcp LISTEN 0 10 10.0.0.1%eth0:443 *:*\n"
                         "tcp LISTEN 0 10 [::1]:22 *:*")
        self.assertEqual([r[2] for r in rows], ["loopback", "wildcard", "specific", "loopback"])
        self.assertEqual([r[3] for r in rows], ["IPv4", "IPv6", "IPv4", "IPv6"])
        self.assertNotIn("10.0.0.1", json.dumps(rows))

    def test_container_states_are_distinct(self):
        rows = containers("task\texited\tunhealthy\napp\trunning\tnone")
        self.assertEqual(rows, [["task", "exited", "unhealthy"], ["app", "running", "none"]])
        with self.assertRaises(ValueError):
            containers("bad\trunning\tbroken\tsecret")

    def test_partial_failure_does_not_invent_empty_data_or_leak_errors(self):
        self.assertEqual(section(lambda: []), {"status":"ok", "data":[]})
        self.assertEqual(section(lambda: int("sensitive")), {"status":"invalid"})
        self.assertEqual(section(lambda: memory("MemTotal: 10 kB")), {"status":"invalid"})

    def test_offline_report_escapes_untrusted_data(self):
        page = render({"label":"</script><img src=x>", "sections":{}})
        self.assertNotIn("</script><img", page)
        self.assertIn("connect-src 'none'", page)

class PublicationTests(unittest.TestCase):
    def test_stale_docker_data_and_atomic_replace(self):
        from collect import docker_rows, publish
        import tempfile, os
        from pathlib import Path
        with tempfile.TemporaryDirectory() as base:
            source = Path(base)/"docker.tsv"
            source.write_text("app\trunning\thealthy\n")
            self.assertEqual(docker_rows(source), [["app","running","healthy"]])
            os.utime(source, (1,1))
            self.assertEqual(section(lambda:docker_rows(source)), {"status":"unavailable"})
            path = Path(base)/"inventory.json"
            publish(path, {"schema":1})
            with path.open() as previous:
                publish(path, {"schema":2})
                self.assertEqual(json.load(previous)["schema"], 1)
            self.assertEqual(json.loads(path.read_text())["schema"], 2)
