# ADR 0026 — Archivos: un sitio de paso

## Contexto

Archivos (ADR 0015) era un registro de llegadas: las 30 últimas capturas y
descargas que ASTRA vio entrar, sin buscar, filtrar ni días. Lo más natural con
una isla arriba, soltarle un archivo para luego, no se podía: solo iba al chat o
al móvil. Cada fila sacaba al pasar el ratón hasta seis botones que cortaban el
nombre, uno de ellos una ✕ que parecía borrar y solo quitaba de la lista. Se
sacaba un archivo cada vez.

## Decisión

La isla es el camino corto entre un archivo y donde hace falta: **se deja, se
encuentra y se saca**.

- **Bandeja**: lo que se suelta en la isla se queda arriba del todo de Archivos,
  también al reiniciar, y se arrastra fuera uno a uno o todo junto. Guarda
  rutas, no copias (`state/library.json`). En Windows guarda también el número
  del archivo en su disco: si se renombra o se mueve ahí, se vuelve a encontrar.
  Si se borró, sale atenuado. Al arrastrar encima se elige entre bandeja, chat y
  móvil, los que estén encendidos; con el chat abierto va directo al chat.
- **Una lista**: lo último de Descargas, Capturas y las carpetas que se añadan,
  por días, con filtros solo de los tipos que hay. El buscador filtra al
  instante y sigue por las carpetas del usuario. **Fijados** guarda archivos y
  carpetas, y las carpetas se abren dentro.
- **A un gesto** solo lo de siempre: clic abre, arrastrar saca, un botón lleva a
  la bandeja. Lo demás está en una hoja (⋯ o botón derecho) y, con varios
  elegidos, en una barra. Se van la ✕ («Quitar de la lista») y las filas de
  botones.
- **Los archivos del usuario primero** (`astra-platform/filing.rs`,
  `astra-core/archive.rs`): nunca se reemplaza (`MoveFileExW` sin
  `REPLACE_EXISTING`; un nombre ocupado recibe número); borrar es siempre la
  papelera, y si allí no hay (una carpeta de red) o no cabe, no se toca; papelera, mover y
  cambiar nombre se deshacen. Una carpeta no se borra, mueve ni renombra desde
  aquí. Los programas solo se muestran en su carpeta.
- **Solo lo que Rust listó** (`Known`): una orden de la página con otra ruta se
  rechaza. La IA no conoce lo que hay en Archivos hasta «Preguntar a la IA».
- **Nada espera**: cada carpeta se lee en su hilo con 1,8 s como mucho; una de
  red caída se dice y no frena al resto. De un archivo que está solo en la nube
  no se pide miniatura, texto ni zip, ni se mueve o borra desde aquí: ASTRA no lo
  descarga.
- **Zip** con la `zip` que ya traía el modelo de voz (se suma `zopfli`, que pide
  su `deflate`). Un nombre que sale de la carpeta lo para, los enlaces no se
  extraen, no escribe más de lo que dijo y conserva la marca de internet.

## Consecuencias

El aviso inicial cambia (ASTRA mira lo que ya hay en Descargas y Capturas, no
solo lo nuevo, y busca por nombre): `CONSENT_VERSION` 5, se vuelve a pedir una
vez. La bandeja viene encendida porque solo guarda lo que se le suelta; las
carpetas extra, vacías. En Linux no hay arrastre hacia fuera, «Abrir con…» ni
seguimiento de lo que se mueve; copiar archivos necesita `wl-copy` o `xclip`.
