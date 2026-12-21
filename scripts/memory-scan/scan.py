"""Counts copies of secrets in the memory of a process and all its descendants.

Usage: scan.py ROOT_PID, with a JSON object {label: secret} on stdin. Prints JSON.
The secrets come on stdin so they are never on a command line.
"""

import ctypes as c
import json
import sys
from ctypes import wintypes as w

k32 = c.WinDLL("kernel32", use_last_error=True)


class PROCESSENTRY32W(c.Structure):
    _fields_ = [
        ("dwSize", w.DWORD), ("cntUsage", w.DWORD), ("th32ProcessID", w.DWORD),
        ("th32DefaultHeapID", c.c_size_t), ("th32ModuleID", w.DWORD), ("cntThreads", w.DWORD),
        ("th32ParentProcessID", w.DWORD), ("pcPriClassBase", w.LONG), ("dwFlags", w.DWORD),
        ("szExeFile", w.WCHAR * 260),
    ]


class MEMORY_BASIC_INFORMATION(c.Structure):
    _fields_ = [
        ("BaseAddress", c.c_void_p), ("AllocationBase", c.c_void_p),
        ("AllocationProtect", w.DWORD), ("PartitionId", w.WORD), ("RegionSize", c.c_size_t),
        ("State", w.DWORD), ("Protect", w.DWORD), ("Type", w.DWORD),
    ]


k32.CreateToolhelp32Snapshot.restype = w.HANDLE
k32.OpenProcess.restype = w.HANDLE
k32.VirtualQueryEx.argtypes = [w.HANDLE, c.c_void_p, c.c_void_p, c.c_size_t]
k32.VirtualQueryEx.restype = c.c_size_t
k32.ReadProcessMemory.argtypes = [w.HANDLE, c.c_void_p, c.c_void_p, c.c_size_t, c.c_void_p]
k32.CloseHandle.argtypes = [w.HANDLE]

MEM_COMMIT, PAGE_NOACCESS, PAGE_GUARD = 0x1000, 0x01, 0x100
QUERY_AND_READ = 0x0400 | 0x0010
CHUNK = 16 * 1024 * 1024


def process_tree(root):
    snapshot = k32.CreateToolhelp32Snapshot(0x2, 0)
    entry = PROCESSENTRY32W(dwSize=c.sizeof(PROCESSENTRY32W))
    processes = []
    ok = k32.Process32FirstW(snapshot, c.byref(entry))
    while ok:
        processes.append((entry.th32ProcessID, entry.th32ParentProcessID, entry.szExeFile))
        ok = k32.Process32NextW(snapshot, c.byref(entry))
    k32.CloseHandle(snapshot)

    tree = {pid: name for pid, _, name in processes if pid == root}
    grew = True
    while grew:
        grew = False
        for pid, parent, name in processes:
            if parent in tree and pid not in tree:
                tree[pid] = name
                grew = True
    return tree


def regions(handle):
    address, info = 0, MEMORY_BASIC_INFORMATION()
    while k32.VirtualQueryEx(handle, address, c.byref(info), c.sizeof(info)):
        base = info.BaseAddress or 0
        if info.State == MEM_COMMIT and not info.Protect & (PAGE_NOACCESS | PAGE_GUARD):
            yield base, info.RegionSize
        address = base + info.RegionSize


def scan(pid, needles):
    handle = k32.OpenProcess(QUERY_AND_READ, False, pid)
    if not handle:
        raise c.WinError(c.get_last_error())
    hits = dict.fromkeys(needles, 0)
    scanned = unread = 0
    overlap = max(map(len, needles.values())) - 1
    buffer = c.create_string_buffer(CHUNK)
    read = c.c_size_t()
    for base, size in regions(handle):
        tail = b""
        for offset in range(0, size, CHUNK):
            want = min(CHUNK, size - offset)
            if not k32.ReadProcessMemory(handle, base + offset, buffer, want, c.byref(read)):
                unread += want
                tail = b""
                continue
            data = tail + c.string_at(buffer, read.value)
            scanned += read.value
            for key, needle in needles.items():
                # Only matches that end past the carried-over tail, so none is counted twice.
                hits[key] += data.count(needle, max(0, len(tail) - len(needle) + 1))
            tail = data[-overlap:]
    k32.CloseHandle(handle)
    return hits, scanned, unread


def main():
    secrets = json.load(sys.stdin)
    needles = {
        f"{label}/{encoding}": secret.encode(encoding)
        for label, secret in secrets.items()
        for encoding in ("utf-8", "utf-16-le")
    }
    result = []
    for pid, name in process_tree(int(sys.argv[1])).items():
        try:
            hits, scanned, unread = scan(pid, needles)
            result.append({"pid": pid, "name": name, "hits": hits,
                           "scanned": scanned, "unread": unread})
        except OSError as error:
            result.append({"pid": pid, "name": name, "error": str(error)})
    print(json.dumps(result))


main()
