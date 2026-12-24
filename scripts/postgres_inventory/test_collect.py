import unittest
from collect import history, backup_summary, safe_name


class Tests(unittest.TestCase):
    def test_retention_retries_and_isolation(self):
        old = {"site":"staging","history":[[1], [800000], [900000]]}
        self.assertEqual(history(old,"staging",[900000,3]), [[800000],[900000,3]])
        self.assertEqual(history(old,"production",[900000,3]), [[900000,3]])

    def test_no_failed_or_secret_metadata_in_backup(self):
        stanza = dict(status={"code":0}, backup=[
            dict(timestamp={"stop":12}, type="full", error=False, secret="private"),
            dict(timestamp={"stop":42}, type="diff", error=True)])
        self.assertEqual(backup_summary([stanza]), dict(ok=False,last=12,full=12,kind="full",count=1))
        self.assertFalse(backup_summary([dict(status={"code":0},backup=[])])["ok"])

    def test_never_interpret_database_as_connection_string(self):
        self.assertTrue(safe_name("abc_staging-42"))
        for name in ("host=remote", "postgresql://test", "x\n", "-f"):
            self.assertFalse(safe_name(name))
