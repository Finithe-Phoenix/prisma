# Primera ventana GDI en la Galaxy Tab S9 Ultra

El 21 de diciembre de 2026, Prisma Wine ejecutó Prisma Pixels, un editor de
píxeles Win32 x64, en la SM-X910. La app se actualizó en el perfil 0 y conservó
el paquete de diagnóstico separado. Android abrió la ventana desde el botón
de la app y desde una copia del mismo EXE elegida en Descargas. El PC instaló
el APK, envió los toques de prueba por ADB y recogió la evidencia. El dibujo,
el traductor, Wine y la cola de mensajes se ejecutaron en la tableta.
La sesión física se probó con USB conectado.

## Uso

1. Abrir **Prisma Wine** y tocar **Abrir Prisma Pixels**. La primera ejecución
   tras una instalación nueva necesita unos 4 GB libres para preparar Wine.
2. Elegir un color de la columna derecha y tocar una casilla.
3. Usar **Cerrar ventana** para solicitar WM_CLOSE. Si el programa se bloquea,
   usar **Detener**. Cada sesión tiene una unidad C desechable.
4. Para probar otro EXE x64 de confianza, usar **Elegir .exe** y luego
   **Ejecutar archivo**. Se admite un archivo de hasta 128 MiB con un
   argumento literal opcional. Comparte los permisos de la app.

## Evidencia de F3-XS-008

- APK de depuración prisma-wine-gdi-dba55804.apk, 636916149 bytes. La huella
  de la copia Windows y de base.apk en Android coincidió con la de WSL,
  dba558042e6c9d9989054f509caf0238468b4c9f98f7753ca11c2c3aa103c553.
- [Prisma Pixels](../../tools/windows-apps/oh-my-posh/android/apk/pixels.c),
  PE32+ AMD64, subsistema GUI, 4096 bytes, SHA-256
  2dd7b0a90624bf7d0b44f9df2017ab62223e9241eb6915025071cf56a2d41b48.
- En la prueba de pantalla inicial, la imagen de 640 × 384 ocupó 2478 × 1487
  píxeles de la tableta. La primera celda cambió de 74BFF3 a FA6373. Tras
  cambiar de tinta, la segunda pasó a EBF7FB. Cuatro imágenes recibidas,
  salida del invitado, servidor y espera de bloqueo con código 0.
- El modo window de WineTest importó el binario por el lector de la app y
  comprobó los dos colores, el repintado y el cierre en el APK completo.
  Preparación de 11740 ms, sesión de 2333 ms y espera de 109 ms.
- Tras quitar la instrumentación, se eligió una copia externa desde el
  selector de Android. Preparación de 11429 ms, dos imágenes recibidas,
  cierre 0 y espera de 109 ms. El color modificado sobrevivió a enviar la
  app al fondo y volver con un único supervisor. El prefijo desapareció y
  solo quedó el proceso de la interfaz. Se retiraron las copias de prueba.
- Regresión de consola del APK completo con Oh My Posh 30.6.3, LF, proveedor
  nativo de 20 exportaciones y salida 0. El registro de inicialización
  gráfica advierte que Wine se compiló sin Vulkan.
- Antes de modificar Wine pasaron 1188 pruebas C++ y las dos del verificador.
  En el APK final pasaron las diez pruebas unitarias Android. Se probaron
  en serie los componentes de compilación en WSL. La consola anterior también
  pasó tres ciclos desde su botón con la pantalla desbloqueada.

Los primeros intentos se cancelaron con código 143. El proceso auxiliar
necesitaba cargar el controlador sin pantalla física y la interfaz seguía
mostrando el lanzador tras leer la imagen. Se corrigieron ambas rutas y se
retiró el diagnóstico temporal. Registros en
%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\gui y
~/prisma-logs/F3-WN-019-20261221/ (gdi3, guigradle3, guiSign y gui/baseline).

## Alcance

Se presenta la última superficie GDI del proceso principal. Se admite un
toque como clic izquierdo y el cierre de la ventana. El funcionamiento se
verificó con un programa gráfico propio. Siguen pendientes el texto con
fuentes de Windows, teclado, arrastre, varias ventanas simultáneas,
aceleración gráfica y validación de aplicaciones de terceros.
La transferencia por archivos privados está pensada para dibujos de baja
frecuencia. No se ha medido su rendimiento para animación o vídeo.

La [versión con unidad C persistente](PERSISTENCIA-SM-X910.md) conserva el dibujo entre sesiones.
