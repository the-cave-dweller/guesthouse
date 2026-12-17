// SPDX-License-Identifier: GPL-2.0-or-later
// Export a selected directory below an existing Guesthouse share. Each
// instance gets a pinned directory descriptor, never a path from the VM.
#define _GNU_SOURCE
#define FUSE_USE_VERSION 31
#include <fuse3/fuse.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <linux/openat2.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <pthread.h>
#include <poll.h>
#include <sys/prctl.h>
#include <sys/statvfs.h>
#include <sys/syscall.h>
#include <unistd.h>

static int root;

// Hide only directory shortcuts targeting this Known Folder at the
// root of this mount. Never remove, rewrite or follow a user's shortcut.
struct needle { unsigned char data[160]; size_t size; };
static struct needle targets[3];

static int parse_target(struct needle *n, const char *s) {
    size_t len = strlen(s);
    if (!len || len % 2 || len > sizeof(n->data) * 2) return -1;
    n->size = len / 2;
    for (size_t i = 0; i < n->size; ++i) {
        if (sscanf(s + 2*i, "%2hhx", &n->data[i]) != 1) return -1;
    }
    return 0;
}

static int recursive_link(int dir, const char *name, const struct stat *st) {
    static const unsigned char shell_link[] = {
        0x4c,0,0,0,1,0x14,2,0,0,0,0,0,0xc0,0,0,0,0,0,0,0x46
    };
    if (!targets[0].size || !S_ISREG(st->st_mode) || st->st_size < 76 || st->st_size > 8192)
        return 0;
    const char *ext = strrchr(name, '.');
    if (!ext || strcasecmp(ext, ".lnk")) return 0;
    int fd = openat(dir, name, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
    if (fd < 0) return 0;
    struct stat check;
    unsigned char data[8192];
    ssize_t len = (!fstat(fd, &check) && st->st_dev == check.st_dev &&
                   st->st_ino == check.st_ino && check.st_nlink == 1)
                ? read(fd, data, sizeof data) : -1;
    close(fd);
    if (len < 76 || memcmp(data, shell_link, sizeof shell_link) || !(data[24] & 0x10)
        || !memmem(data, len, targets[0].data, targets[0].size)) return 0;
    return memmem(data, len, targets[1].data, targets[1].size) ||
           memmem(data, len, targets[2].data, targets[2].size);
}

// Resolve every component under the original folder. A volume selected
// explicitly may live on any disk. Submounts need their own selection.
static int beneath(const char *path, int flags, mode_t mode) {
    if (!path || *path != '/' || strstr(path, "/.")) return -ENOENT;
    struct open_how how = {
        .flags = flags | O_CLOEXEC,
        .mode = mode,
        .resolve = RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_XDEV,
    };
    int fd = syscall(SYS_openat2, root, path[1] ? path + 1 : ".", &how, sizeof how);
    return fd < 0 ? -errno : fd;
}

static int allowed(const struct stat *st) {
    return S_ISDIR(st->st_mode) || (S_ISREG(st->st_mode) && st->st_nlink == 1);
}

static int describe(const char *path, struct stat *st, struct fuse_file_info *fi) {
    int fd = fi ? (int)fi->fh : beneath(path, O_PATH, 0);
    if (fd < 0) return fd;
    int rc = fstat(fd, st) < 0 ? -errno : (allowed(st) ? 0 : -ENOENT);
    if (!fi) close(fd);
    return rc;
}

static int list(const char *path, void *buf, fuse_fill_dir_t emit, off_t offset,
                struct fuse_file_info *fi, enum fuse_readdir_flags flags) {
    (void)fi; (void)flags;
    int fd = beneath(path, O_RDONLY | O_DIRECTORY, 0);
    if (fd < 0) return fd;
    DIR *dir = fdopendir(fd);
    if (!dir) { int err = -errno; close(fd); return err; }
    if (offset) seekdir(dir, offset);
    int rc = 0;
    for (;;) {
        errno = 0;
        struct dirent *entry = readdir(dir);
        if (!entry) { rc = -errno; break; }
        const char *name = entry->d_name;
        if (*name == '.' && strcmp(name, ".") && strcmp(name, "..")) continue;
        struct stat st;
        if (fstatat(fd, name, &st, AT_SYMLINK_NOFOLLOW) || !allowed(&st)) continue;
        if (!strcmp(path, "/") && recursive_link(fd, name, &st)) continue;
        if (emit(buf, name, NULL, telldir(dir), 0)) break;
    }
    closedir(dir);
    return rc;
}

static int open_file(const char *path, struct fuse_file_info *fi, int create) {
    int flags = (fi->flags & (O_ACCMODE | O_APPEND | O_SYNC)) | O_NONBLOCK | O_NOCTTY;
    if (create) flags |= O_CREAT | O_EXCL;
    int fd = beneath(path, flags, create ? 0600 : 0);
    if (fd < 0) return fd;
    struct stat st;
    int rc = fstat(fd, &st) < 0 ? -errno : 0;
    if (!rc && (!S_ISREG(st.st_mode) || !allowed(&st))) rc = -EACCES;
    if (!rc && (fi->flags & O_TRUNC) && ftruncate(fd, 0)) rc = -errno;
    if (rc) { close(fd); return rc; }
    fi->fh = fd;
    fi->direct_io = 1;
    return 0;
}

static int open_existing(const char *path, struct fuse_file_info *fi) {
    return open_file(path, fi, 0);
}
static int create_file(const char *path, mode_t mode, struct fuse_file_info *fi) {
    (void)mode;
    return open_file(path, fi, 1);
}
static int release_file(const char *path, struct fuse_file_info *fi) {
    (void)path;
    return close(fi->fh) ? -errno : 0;
}
static int read_file(const char *path, char *buf, size_t size, off_t pos, struct fuse_file_info *fi) {
    (void)path;
    ssize_t n = pread(fi->fh, buf, size, pos);
    return n < 0 ? -errno : (int)n;
}
static int write_file(const char *path, const char *buf, size_t size, off_t pos, struct fuse_file_info *fi) {
    (void)path;
    ssize_t n = pwrite(fi->fh, buf, size, pos);
    return n < 0 ? -errno : (int)n;
}
static int sync_file(const char *path, int data_only, struct fuse_file_info *fi) {
    (void)path;
    return (data_only ? fdatasync(fi->fh) : fsync(fi->fh)) ? -errno : 0;
}
static int resize(const char *path, off_t size, struct fuse_file_info *fi) {
    struct fuse_file_info opened = {.flags = O_WRONLY};
    if (!fi) {
        int rc = open_existing(path, &opened);
        if (rc) return rc;
    }
    int rc = ftruncate(fi ? fi->fh : opened.fh, size) ? -errno : 0;
    if (!fi) close(opened.fh);
    return rc;
}

// Mutations use a resolved parent and a single basename. Never concatenate
// user-supplied components after the containment check.
static int parent(const char *path, const char **leaf) {
    const char *last = strrchr(path, '/');
    if (!last || !last[1] || last[1] == '.') return -EACCES;
    *leaf = last + 1;
    char dir[PATH_MAX];
    size_t size = last == path ? 1 : (size_t)(last - path);
    if (size >= sizeof dir) return -ENAMETOOLONG;
    memcpy(dir, path, size);
    dir[size] = 0;
    return beneath(dir, O_PATH | O_DIRECTORY, 0);
}
static int make_dir(const char *path, mode_t mode) {
    (void)mode;
    const char *name;
    int fd = parent(path, &name);
    if (fd < 0) return fd;
    int rc = mkdirat(fd, name, 0700) ? -errno : 0;
    close(fd);
    return rc;
}
static int remove_one(const char *path, int flags) {
    const char *name;
    int fd = parent(path, &name);
    if (fd < 0) return fd;
    struct stat st;
    int rc = fstatat(fd, name, &st, AT_SYMLINK_NOFOLLOW) ? -errno : 0;
    if (!rc && !allowed(&st)) rc = -EACCES;
    if (!rc && unlinkat(fd, name, flags)) rc = -errno;
    close(fd);
    return rc;
}
static int del_file(const char *path) { return remove_one(path, 0); }
static int del_dir(const char *path) { return remove_one(path, AT_REMOVEDIR); }

static int move_one(const char *src, const char *dst, unsigned flags) {
    if (flags & ~RENAME_NOREPLACE) return -EINVAL;
    const char *from, *to;
    int a = parent(src, &from);
    if (a < 0) return a;
    int b = parent(dst, &to);
    if (b < 0) { close(a); return b; }
    struct stat st;
    int rc = fstatat(a, from, &st, AT_SYMLINK_NOFOLLOW) ? -errno : 0;
    if (!rc && !allowed(&st)) rc = -EACCES;
    if (!rc && !fstatat(b, to, &st, AT_SYMLINK_NOFOLLOW) && !allowed(&st)) rc = -EACCES;
    if (!rc && renameat2(a, from, b, to, flags)) rc = -errno;
    close(a); close(b);
    return rc;
}
static int capacity(const char *path, struct statvfs *buf) {
    (void)path;
    return fstatvfs(root, buf) ? -errno : 0;
}
static const struct fuse_operations actions = {
    .getattr = describe, .readdir = list, .open = open_existing, .create = create_file,
    .release = release_file, .read = read_file, .write = write_file, .fsync = sync_file,
    .truncate = resize, .mkdir = make_dir, .unlink = del_file, .rmdir = del_dir,
    .rename = move_one, .statfs = capacity,
};
// A transient user service can outlive a crashed viewer. A pidfd tracks
// the owner even across PID reuse. FUSE unmounts when this service ends.
static void *watch_owner(void *arg) {
    struct pollfd owner = {.fd = *(int *)arg, .events = POLLIN};
    while (poll(&owner, 1, -1) < 0 && errno == EINTR) {}
    kill(getpid(), SIGTERM);
    return NULL;
}

int main(int argc, char **argv) {
    // Check the dynamic linker and library without opening a directory or mounting.
    if (argc == 2 && strcmp(argv[1], "--probe-fuse") == 0) return fuse_version() > 0 ? 0 : 1;
    if ((argc != 6 && argc != 9) || argv[1][0] != '/' || argv[2][0] != '/' || geteuid() == 0) return 2;
    if (argc == 9) {
        for (int i = 0; i < 3; ++i)
            if (parse_target(&targets[i], argv[6+i])) return 2;
    }
    int owner = syscall(SYS_pidfd_open, atoi(argv[5]), 0);
    if (owner < 0) return 2;
    struct open_how how = {.flags = O_PATH | O_CLOEXEC | O_DIRECTORY, .resolve = RESOLVE_NO_SYMLINKS};
    root = syscall(SYS_openat2, AT_FDCWD, argv[1], &how, sizeof how);
    struct stat st;
    if (root < 0 || fstat(root, &st) || st.st_dev != strtoull(argv[3], NULL, 10)
        || st.st_ino != strtoull(argv[4], NULL, 10)) return 2;
    if (lstat(argv[2], &st) || !S_ISDIR(st.st_mode) || st.st_uid != geteuid()) return 2;
    pthread_t monitor;
    if (pthread_create(&monitor, NULL, watch_owner, &owner)) return 2;
    char *args[] = {"personal", "-f", "-s", "-o",
        "default_permissions,auto_unmount,noexec,nosuid,nodev,attr_timeout=0,entry_timeout=0,negative_timeout=0",
        argv[2], NULL};
    return fuse_main(6, args, &actions, NULL);
}
