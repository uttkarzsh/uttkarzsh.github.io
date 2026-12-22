# rias

código: github.com/uttkarzsh/rias

el sistema operativo de núcleo carmesí. un so x86_64 de afición, escrito desde cero en rust, para aprender cómo funcionan los kernels construyendo uno: arranque, interrupciones, paginación, asignadores y multitarea, pieza a pieza, sin biblioteca estándar debajo. arranca en qemu en `riash`, su propia shell, con un sistema de archivos en memoria para jugar.

           _            ___  ____
      _ __(_) __ _ ___ / _ \/ ___|
     | '__| |/ _` / __| | | \___ \
     | |  | | (_| \__ \ |_| |___) |
     |_|  |_|\__,_|___/\___/|____/

## lo que sabe hacer

- [x] arranca en x86_64 con el crate `bootloader`, en qemu
- [x] modo texto vga con colores y cursor parpadeante, y registro por puerto serie
- [x] interrupciones: excepciones de la cpu, doble fallo en su propia pila, el temporizador y el teclado
- [x] paginación de 4 niveles, un asignador de marcos a partir del mapa de memoria del arranque y un heap de 100 KiB, así que `Box`, `Vec` y `String` funcionan
- [x] tareas async en un ejecutor cooperativo
- [x] `riaFS`, un sistema de archivos en memoria con directorios y rutas
- [x] `riash`, una shell. tiene `riasfetch`, obviamente

## riash

    sistema    help echo clear uptime meminfo riasfetch reboot shutdown
    archivos   ls cd pwd mkdir touch cat write append rm rmdir

## lo que todavía no

- [ ] guardar archivos entre reinicios: riaFS vive en la ram. lo siguiente, un driver de disco y un formato en disco
- [ ] ejecutar programas: todo corre en el kernel. lo siguiente, modo usuario, procesos y llamadas al sistema
- [ ] multitarea expropiativa: las tareas solo cambian en un `.await`
- [ ] comodidades de shell: historial, flechas, autocompletado
- [ ] hardware real: solo arranque bios en qemu, sin uefi, un núcleo

## cómo correrlo

    cargo run     # arrancarlo en qemu
    cargo test    # los tests del kernel, también en qemu

necesita rust nightly, qemu, `rust-src`, `llvm-tools-preview` y `bootimage`.

nació del blog de philipp oppermann, os.phil-opp.com
