# rias

code: github.com/uttkarzsh/rias

the crimson-kerneled operating system. a hobby x86_64 os, written from scratch in rust, to learn how kernels work by building one: boot, interrupts, paging, allocators and multitasking, one piece at a time, with no standard library underneath. it boots in qemu into `riash`, its own shell, with an in-memory filesystem to play with.

           _            ___  ____
      _ __(_) __ _ ___ / _ \/ ___|
     | '__| |/ _` / __| | | \___ \
     | |  | | (_| \__ \ |_| |___) |
     |_|  |_|\__,_|___/\___/|____/

## what it can do

- [x] boots on x86_64 through the `bootloader` crate, in qemu
- [x] vga text mode with colours and a blinking cursor, and logs over serial
- [x] interrupts: cpu exceptions, a double fault on its own stack, the timer and the keyboard
- [x] 4-level paging, a frame allocator from the boot memory map, and a 100 KiB heap, so `Box`, `Vec` and `String` work
- [x] async tasks on a cooperative executor
- [x] `riaFS`, an in-memory filesystem with directories and paths
- [x] `riash`, a shell. it has `riasfetch`, obviously

## riash

    system   help echo clear uptime meminfo riasfetch reboot shutdown
    files    ls cd pwd mkdir touch cat write append rm rmdir

## what it can't, yet

- [ ] keep files across reboots: riaFS lives in ram. next, a disk driver and an on-disk format
- [ ] run programs: everything runs in the kernel. next, user mode, processes and system calls
- [ ] preemptive multitasking: tasks only switch at an `.await`
- [ ] shell comforts: history, arrow keys, tab completion
- [ ] real hardware: bios boot in qemu only, no uefi, one core

## running it

    cargo run     # boot it in qemu
    cargo test    # the kernel's tests, also in qemu

it needs nightly rust, qemu, `rust-src`, `llvm-tools-preview` and `bootimage`.

it grew out of philipp oppermann's blog, os.phil-opp.com
