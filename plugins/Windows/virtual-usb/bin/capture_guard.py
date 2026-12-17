"""Tie the Linux GStreamer process to the lifetime of its capture thread."""
import ctypes
import os
import signal
import sys


def main():
    if len(sys.argv) < 3 or sys.argv[2] != "gst-launch-1.0":
        return 1
    parent = int(sys.argv[1])
    # Setting this from preexec_fn is unsafe in the threaded Qt host. Check
    # for an already orphaned helper after installing the kernel death signal.
    pr_set_pdeathsig = 1
    if ctypes.CDLL(None).prctl(pr_set_pdeathsig, signal.SIGKILL, 0, 0, 0):
        return 1
    if os.getppid() != parent:
        return 1
    os.execvp(sys.argv[2], sys.argv[2:])


if __name__ == "__main__":
    sys.exit(main())
