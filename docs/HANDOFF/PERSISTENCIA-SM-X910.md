# Unidad C y terminal en la Galaxy Tab S9 Ultra

## Uso en Prisma Wine

1. Toca **Abrir terminal CMD**. El primer inicio prepara Wine. Las siguientes
   aperturas reutilizan el mismo sistema de archivos y registro.
2. Usa **Windows**, **System32** o **Mis apps** para cambiar de carpeta.
   **Listar** ejecuta `dir /a`. **Subir** vuelve al directorio superior.
   Se puede escribir un comando y pulsar Intro o **Enviar**.
3. Para comprobar la persistencia, crea un archivo con los siguientes comandos.

```bat
cd /d C:\Prisma
echo Hola desde la tableta>ejemplo.txt
exit
```

Vuelve a abrir CMD y ejecuta lo siguiente.

```bat
type C:\Prisma\ejemplo.txt
dir C:\Windows\System32\cmd.exe
dir C:\Prisma\Apps
```

**Cerrar** envía `exit`. Reserva **Detener** para un proceso bloqueado.
Usa **Elegir .exe** para copiar un PE x64 de confianza de hasta 128 MiB.
Los nombres repetidos se distinguen con un sufijo. Abre los programas
gráficos desde **Mis programas** para conectar la pantalla GDI.
Prisma Pixels guarda cada cambio en `C:\Prisma\Pixels.dat`.

## Alcance de los datos

El perfil diario vive en `no_backup/windows` del usuario Android de la app.
Incluye `drive_c`, el directorio personal, el registro y los enlaces de
unidades. La imagen de Wine se instala aparte en `no_backup/wine`.
Al cerrar se descartan los intercambios de imagen y entrada. El diagnóstico
de versión usa `no_backup/prefix` y la prueba de persistencia crea su propio
directorio temporal. Ninguno debe eliminar el perfil diario.

CMD es el intérprete de Wine conectado por tuberías, con página de códigos
437 y hasta 1024 caracteres por orden. No incluye PowerShell, PTY ni un
escritorio completo. La unidad C muestra el sistema de Wine dentro de Prisma.
No monta la PC ni la raíz de Android. Todos los programas comparten los
permisos y datos de la app.

Cada apertura inicia un proceso nuevo. Los cambios sin guardar, las variables
de sesión y el historial de terminal se pierden al salir. Una interrupción
durante la escritura puede dejar datos incompletos. Borrar los datos de
Android o desinstalar la app elimina el perfil. No hay copia externa ni
migración garantizada entre versiones distintas del motor.

## Verificación local del 21 de diciembre de 2026

Galaxy Tab S9 Ultra SM-X910, usuario 0, paquete dev.prismaemu.app.wine.
APK inicial de persistencia prisma-wine-persistent-4237b824.apk, 636973493 bytes.
Se verificó la firma y se comparó el SHA-256 de la copia instalada con
`4237b8242a38861a3fa79d4872ad8e071a29d7a5ad8dc02e72b9d1a309c63bdd`.

- El teclado envió `dir cmd.exe` en System32 y permitió crear una carpeta
  en la raíz. Se cerraron CMD y Wine con código 0. Después del cierre
  forzado de la app en reposo y de instalar el APK completo con `install -r`,
  el listado inicial mostró la misma carpeta. Se eliminó con `rmdir`.
- Una casilla de Prisma Pixels cambió de azul a rojo. El archivo de 240 bytes
  mantuvo la misma huella y la pantalla volvió a mostrar el color #FA6373
  al reabrir. Se restauró el azul inicial. No se reinició Android.
- La instrumentación `persistent` creó un archivo con el texto México,
  un valor en HKCU y una copia de Pix.exe en un perfil aislado. La segunda
  sesión leyó los tres y reutilizó Wine. El modo `window` probó dibujo, toque,
  repintado y cierre. Pasaron también `cancel`, `console` y `failure`.
- Compilación serial offline en Ubuntu 22.04 WSL2. Se ejecutaron 14 pruebas
  unitarias Gradle, dos pruebas Python del empaquetado y una comprobación
  previa del núcleo con 1188 pruebas CTest. Todas pasaron.
- En el primer APK de persistencia, los tres ciclos limpios de Oh My Posh
  entregaron `30.6.3` con LF, proveedor nativo, invitado y servidor con
  código 0. El verificador independiente confirmó los tres resultados.

### Corrección del catálogo

El selector de Android importó una copia de Prisma Pixels. Tras reiniciar
Prisma, CMD la encontró en `C:\Prisma\Apps`, pero el catálogo no la mostraba.
La comparación global de rutas se reemplazó por una comprobación de cada
directorio dentro del perfil privado. Se añadió una prueba con un alias de
la ruta base y un enlace inválido dentro de la unidad.

APK final de depuración prisma-wine-persistent-0b5404d6.apk, 636973493 bytes.
SHA-256 instalado
`0b5404d6210adedb979deb355a2df716d430f5c0c383c40709a3ade462405a93`.
Se repitieron `window` y `persistent` con la restauración del listado y la
validación del EXE. Se comprobó que **Ejecutar archivo** abre la ventana del
programa guardado sin seleccionar otra vez el original en Android.

Registros locales en `~/prisma-logs/F3-WN-019-20261221/`. Los archivos
`persistNative1.log`, `persistGuest1.log`, `persistBuild3.log` y
`persistSign3.log` tienen códigos 0 en los respectivos archivos `.exit`.
Las salidas de los tres ciclos y el resultado de `verify.py` están en
`persistent/verify/files` y `persistent/verify.log`. Las capturas y los
resultados de instrumentación se guardaron en
`%LOCALAPPDATA%\Prisma\diagnostics\SM-X910-20261221\persistent`.
