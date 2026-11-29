"""image: a harness whose pin fails is left out, and the snapshot is still written. A fake node plays sbx.mjs and runs the
user script here, on three throwaway harness files; no box, no network."""
import os, shutil, subprocess, tempfile, unittest

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "image")
NODE = """#!/bin/sh
shift
case "$1" in
  create) echo '{"name":"box1"}' ;;
  exec) case " $* " in *" --sudo "*) ;; *) HOME="$FAKE_HOME" bash "$4" ;; esac ;;
  snapshot) echo '{"snapshot":"snap1"}' ;;
esac
"""
HARNESSES = {  # name: (version, version_cmd, install)
    "broken": ("2.0.0", "echo 2.0.0", "echo boom; false"),
    "ok": ("1.2.3", "echo ok 1.2.3", "true"),
    "old": ("3.0.0", "echo 2.9.0", "true"),
}


class LeftOut(unittest.TestCase):
    def test_a_failed_install_or_version_check_leaves_out_that_harness_only(self):
        tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, tmp, True)
        pad, bin_, home = (os.path.join(tmp, d) for d in ("pad", "bin", "home"))
        for d in (os.path.join(pad, "harnesses"), bin_, home):
            os.makedirs(d)
        shutil.copy(SCRIPT, os.path.join(pad, "image"))
        with open(os.path.join(bin_, "node"), "w") as fh:
            fh.write(NODE)
        os.chmod(os.path.join(bin_, "node"), 0o755)
        for name, (v, cmd, install) in HARNESSES.items():
            with open(os.path.join(pad, "harnesses", name + ".toml"), "w") as fh:
                fh.write("version = %r\nversion_cmd = %r\ninstall = %r\n" % (v, cmd, install))
        env = dict(os.environ, PATH=bin_ + os.pathsep + os.environ["PATH"], FAKE_HOME=home)
        r = subprocess.run(["bash", os.path.join(pad, "image")], env=env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        with open(os.path.join(pad, "image.id")) as fh:
            self.assertEqual(fh.read(), "snap1\n")
        left = [ln for ln in r.stdout.splitlines() if ln.startswith("image: left out:")]
        self.assertEqual([ln.split(":", 2)[2].split() for ln in left], [["broken", "old"]], r.stdout)


if __name__ == "__main__":
    unittest.main()
