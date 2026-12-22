# cómo moverse

esta web es un pequeño neovim, con las teclas de lazyvim. en el móvil, toca una línea para ir a ella y toca `:` arriba a la derecha para los comandos.

## moverse

    h j k l       izquierda, abajo, arriba, derecha
    w b e         por palabras. W B E se saltan la puntuación
    0 $           inicio, final de la línea
    gg G          principio, final
    { }           párrafo anterior, siguiente
    C-d C-u       media página abajo, arriba
    f t ; ,       hasta un carácter de la línea, y otra vez
    %             el paréntesis que cierra
    s             flash: escribe unas letras y luego la etiqueta roja

los números de línea cuentan desde el cursor: para bajar 7 líneas, escribe `7j`.

## archivos

    enter         abrir el enlace bajo el cursor
    H L           pestaña anterior, siguiente
    space e       el explorador
    space ff      buscar un archivo
    space fg      buscar en el texto de todos
    space fb      los buffers abiertos
    space bd      cerrar esta pestaña
    space gl      los commits recientes del proyecto, de github

## buscar

    / ?           buscar hacia delante, hacia atrás
    n N           siguiente, anterior
    * #           la palabra bajo el cursor
    esc           quitar el resaltado

## editar

todo funciona. `:w` guarda tus cambios en este navegador, `:e!` descarta lo que no hayas escrito.

    i a o         modo inserción, esc para salir
    v V           seleccionar caracteres, líneas, y luego d c y ~ o p
    d c y         borrar, cambiar, copiar, y luego un movimiento: dw, ciw, yy, d$
    x p u C-r     cortar, pegar, deshacer, rehacer

## comandos

    :colorscheme       tokyonight, catppuccin, gruvbox... tab completa
    :language english  in english
    :e plonk.md        abrir un archivo
    :restart           este archivo como lo tiene la web, deshaciendo :w
    :help              todas las teclas
    :q                 cerrar esta pestaña

pulsa espacio y espera para ver qué puede seguir.
