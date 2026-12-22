import copy
import unittest
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from candidate import verify


class CandidateTests(unittest.TestCase):
    revision = "a" * 40
    image = {"Os": "linux", "Architecture": "amd64", "Config": {
        "User": "10001:10001", "Labels": {"org.opencontainers.image.revision": revision}}}

    def test_matching_release(self):
        verify(self.image, self.revision)

    def test_reject_wrong_platform_user_or_revision(self):
        for field, value in [("Architecture", "arm64"), ("Os", "windows"),
                             ("User", "root"), ("Labels", None)]:
            image = copy.deepcopy(self.image)
            (image if field in image else image["Config"])[field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                verify(image, self.revision)
        for revision in ["b" * 40, "", "main"]:
            with self.assertRaises(ValueError):
                verify(self.image, revision)


if __name__ == "__main__":
    unittest.main()
