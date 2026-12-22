# azazel

código: github.com/uttkarzsh/azazel

un compañero de equipo con ia que clasifica tus issues de github. etiqueta un issue con `azazel` y lee tu código, busca issues anteriores y responde con la causa probable, los archivos implicados, posibles duplicados y una estimación de dificultad. luego etiqueta el issue.

es de solo lectura por diseño: puede comentar y etiquetar, pero nunca puede cambiar tu código.

## cómo funciona

    issue etiquetado -> webhook firmado -> fastapi -> tarea en segundo plano
      -> bucle del agente <-> herramientas de solo lectura: archivos, búsqueda, commits, issues
      -> código normal publica el comentario y las etiquetas

un bucle pequeño de llamadas a herramientas, sin framework de agentes. el modelo decide qué leer a continuación hasta tener una respuesta. nunca escribe nada por sí mismo.

## seguridad

cualquiera puede escribir un issue, así que su texto no es de fiar. los límites están en el código, no solo en el prompt:

- sin shell, sin ejecutar código, sin pushes
- el acceso a archivos no puede salir del repo clonado ni leer `.git`, ni siquiera con enlaces simbólicos
- las etiquetas fuera de una lista fija se descartan, escriba lo que escriba el modelo
- límites estrictos de pasos, tokens y tiempo de búsqueda

## evaluación

nueve issues realistas contra un repo de demostración con cinco bugs plantados. etiquetas, archivos y duplicados se comprueban exactamente, y ningún modelo califica la salida.

las trazas mostraron que el modelo encontraba un duplicado, lo nombraba y luego no ponía la etiqueta `duplicate`. pedir todas las etiquetas que encajen lo arregló pero rompió etiquetas en otros casos. pedir `duplicate` solo cuando nombra uno lo arregló sin romper nada.

funciona con cualquier modelo compatible con openai que admita llamadas a herramientas.
