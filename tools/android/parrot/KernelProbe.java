package dev.prismaemu.linux;

import android.app.Activity;
import android.app.Dialog;
import android.graphics.Color;
import android.graphics.drawable.ColorDrawable;
import android.os.SystemClock;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.EditText;
import android.view.inputmethod.EditorInfo;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.DataInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicBoolean;

final class KernelProbe {
    private static final int SIZE = 14328320;
    private static final AtomicBoolean running = new AtomicBoolean();
    private final LinuxActivity host;
    private final Button launch;
    enum Mode { SHORT, BARE, INIT, CONSOLE }
    private final Mode mode;
    private final boolean extended, withInit;
    private static final int BUSYBOX_SIZE = 2193272;
    private final Dialog panel;
    private final TextView status, detail, note, preview;
    private String pendingPreview;
    private final LinearLayout console;
    private final EditText command;
    private static final byte[] EMPTY = new byte[0];
    private byte[] pending = EMPTY;
    private int cursor;
    private final Button action, longer, initButton, shellButton;
    private volatile boolean cancelled;
    private boolean done;
    private long start, lastRefresh;

    private native String run(byte[] image, boolean extended, byte[] busybox, boolean console);

    private static File busybox(Activity host) {
        return new File(host.getNoBackupFilesDir(), "busybox-amd64");
    }

    private static File kernel(Activity host) {
        return new File(host.getNoBackupFilesDir(), "parrot-7.5-amd64.vmlinuz");
    }

    static boolean available(Activity host) {
        return kernel(host).isFile();
    }

    KernelProbe(LinuxActivity host, Button launch, Mode mode) {
        this.mode = mode;
        this.withInit = mode == Mode.INIT || mode == Mode.CONSOLE;
        this.host = host;
        this.launch = launch;
        this.extended = mode != Mode.SHORT;
        Studio ui = new Studio(host);
        panel = new Dialog(host);
        panel.requestWindowFeature(Window.FEATURE_NO_TITLE);
        panel.setCanceledOnTouchOutside(false);
        panel.setOnCancelListener(d -> cancel());
        ScrollView scroll = new ScrollView(host);
        LinearLayout card = ui.group(true, 24);
        card.setBackground(ui.panel(Studio.CARD, 22));
        scroll.addView(card);
        ui.label(card, "PRISMA CORE    /    AMD64", 13, Studio.MINT, true);
        ui.space(card, 10);
        status = ui.label(card, "Verificando el kernel…", 23, Studio.WHITE, true);
        ui.space(card, 14);
        detail = ui.label(card, "Parrot 7.5   ·   96 MiB   ·   1 CPU", 15, Studio.WHITE, false);
        detail.setLineSpacing(ui.dp(3), 1);
        ui.space(card, 16);
        note = ui.label(card, extended
            ? (mode == Mode.CONSOLE ? "Esperando la consola de BusyBox amd64. Arranque experimental sin disco."
                : withInit ? "Initramfs de diagnóstico con BusyBox amd64. Sin disco."
                : "La prueba puede tardar varios minutos. Puedes detenerla en cualquier momento.")
            : "Prueba breve del descompresor. El escritorio ARM64 se mantiene separado.",
            14, Studio.MUTED, false);
        preview = ui.label(card, "", 13, Studio.MINT, false);
        preview.setTypeface(android.graphics.Typeface.MONOSPACE);
        preview.setTextDirection(View.TEXT_DIRECTION_LTR);
        preview.setPadding(0, ui.dp(12), 0, 0);
        preview.setVisibility(View.GONE);
        console = ui.group(false, 0);
        console.setVisibility(View.GONE);
        command = new EditText(host);
        command.setHint("Orden para Linux amd64");
        command.setTextColor(Studio.WHITE);
        command.setHintTextColor(Studio.MUTED);
        command.setTextSize(15);
        command.setInputType(android.text.InputType.TYPE_CLASS_TEXT
            | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        command.setSingleLine(true);
        command.setImeOptions(EditorInfo.IME_ACTION_SEND | EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        command.setFilters(new android.text.InputFilter[] {new android.text.InputFilter.LengthFilter(256)});
        command.setOnEditorActionListener((v, id, event) -> {
            if (id != EditorInfo.IME_ACTION_SEND && id != EditorInfo.IME_NULL) return false;
            if (event == null || event.getAction() == android.view.KeyEvent.ACTION_DOWN) submit();
            return true;
        });
        console.addView(command);
        ui.stretch(command);
        ui.space(console, 8);
        ui.button(console, "Enviar", true, this::submit);
        card.addView(console);
        ui.space(card, 18);
        LinearLayout controls = ui.group(false, 0);
        card.addView(controls);
        action = ui.button(controls, "Detener", true, () -> {
            if (done) panel.dismiss();
            else {
                cancelled = true;
                actionStopping();
            }
        });
        ui.space(controls, 8);
        longer = ui.button(controls, "Prueba extensa", false, () -> {
            panel.dismiss();
            host.showKernel(launch, Mode.BARE);
        });
        longer.setVisibility(View.GONE);
        initButton = ui.button(card, "Probar con initramfs", false, () -> {
            panel.dismiss();
            host.showKernel(launch, Mode.INIT);
        });
        initButton.setVisibility(View.GONE);
        shellButton = ui.button(card, "Iniciar consola amd64", true, () -> {
            panel.dismiss();
            host.showKernel(launch, Mode.CONSOLE);
        });
        shellButton.setVisibility(View.GONE);
        panel.setContentView(scroll);
    }

    private void actionStopping() {
        action.setEnabled(false);
        action.setText("Deteniendo…");
        clearConsole();
    }

    private String execute() throws IOException {
        File file = kernel(host);
        if (file.length() != SIZE) return "Tamaño incorrecto del kernel de laboratorio.";
        byte[] bytes = new byte[SIZE];
        try (DataInputStream input = new DataInputStream(new FileInputStream(file))) {
            input.readFully(bytes);
            if (input.read() != -1) return "La imagen cambió durante la lectura.";
        }
        System.loadLibrary("prisma_system");
        // The Rust loader verifies the hash of this exact snapshot before decoding.
        byte[] binary = null;
        if (withInit) {
            File source = busybox(host);
            if (source.length() != BUSYBOX_SIZE) return "Tamaño incorrecto de BusyBox.";
            binary = new byte[BUSYBOX_SIZE];
            try (DataInputStream input = new DataInputStream(new FileInputStream(source))) {
                input.readFully(binary);
                if (input.read() != -1) return "BusyBox cambió durante la lectura.";
            }
        }
        return run(bytes, extended, binary, mode == Mode.CONSOLE);
    }

    // Called synchronously from the Rust worker between complete instructions.
    private byte[] progress(long steps, long pc, long jit, long bytes, String serial, int room) {
        if (cancelled) return null;
        refresh(steps, pc, jit, bytes, serial, room >= 0);
        synchronized (this) {
            if (cancelled) return null;
            if (room <= 0 || cursor == pending.length) return EMPTY;
            int next = Math.min(cursor + room, pending.length);
            byte[] part = Arrays.copyOfRange(pending, cursor, next);
            cursor = next;
            if (cursor == pending.length) {
                pending = EMPTY;
                cursor = 0;
            }
            return part;
        }
    }

    private synchronized void submit() {
        if (cancelled || done || !console.isShown()) return;
        if (pending.length != 0) {
            command.setError("La consola todavía recibe la orden anterior");
            return;
        }
        String line = command.getText().toString();
        if (line.indexOf('\n') >= 0 || line.indexOf('\r') >= 0 || line.indexOf(0) >= 0) {
            command.setError("Envía una sola línea");
            return;
        }
        pending = (line + "\r").getBytes(StandardCharsets.UTF_8);
        command.setText("");
    }

    private synchronized void clearConsole() {
        pending = EMPTY;
        cursor = 0;
        command.setText("");
        console.setVisibility(View.GONE);
    }

    private void refresh(long steps, long pc, long jit, long bytes, String serial, boolean interactive) {
        if (serial != null) pendingPreview = serial;
        long now = SystemClock.elapsedRealtime();
        // Keep accessibility announcements stable while polling cancellation more often.
        // Publish guest output immediately, letting a quiet prompt stay accessible.
        if (steps != 0 && now - lastRefresh < 1600 && !(interactive && pendingPreview != null)) return;
        lastRefresh = now;
        final String lines = pendingPreview;
        pendingPreview = null;
        long seconds = (now - start) / 1000;
        String text = String.format(Locale.US,
            "%,d instrucciones   ·   %,d con JIT\nRIP 0x%x   ·   %d min %02d s",
            steps, jit, pc, seconds / 60, seconds % 60);
        String sample = bytes == 0 ? "" : String.format(Locale.US, "\nÚltima muestra de RAM   ·   %,d bytes", bytes);
        host.runOnUiThread(() -> {
            if (cancelled || done || !panel.isShowing()) return;
            String title = interactive ? "Consola serie de Linux" :
                extended ? "Prueba extensa en curso" : "Ejecutando el kernel";
            if (!title.contentEquals(status.getText())) status.setText(title);
            if (interactive && console.getVisibility() != View.VISIBLE) {
                preview.setMinLines(9);
                note.setText("BusyBox amd64   ·   Temporal, sin disco");
                console.setVisibility(View.VISIBLE);
            }
            detail.setText(text + sample);
            if (lines != null && !lines.isEmpty()) {
                preview.setText("COM1   /   Linux amd64\n" + lines);
                preview.setVisibility(View.VISIBLE);
            }
        });
    }

    void start() {
        if (!running.compareAndSet(false, true)) {
            android.widget.Toast.makeText(host, "Ya hay una prueba en curso", android.widget.Toast.LENGTH_SHORT).show();
            return;
        }
        launch.setEnabled(false);
        start = SystemClock.elapsedRealtime();
        try {
            panel.show();
            Window window = panel.getWindow();
            if (window != null) {
                window.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
                window.setLayout(Math.min(new Studio(host).dp(600),
                    host.getResources().getDisplayMetrics().widthPixels * 94 / 100), -2);
                window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            }
            new Thread(this::worker, "prisma-kernel").start();
        } catch (RuntimeException | OutOfMemoryError e) {
            running.set(false);
            launch.setEnabled(true);
            cancel();
            android.widget.Toast.makeText(host, "No se pudo iniciar la prueba", android.widget.Toast.LENGTH_LONG).show();
        }
    }

    private void worker() {
        String result;
        try {
            result = execute();
        } catch (IOException | LinkageError | RuntimeException e) {
            result = "No se pudo leer el kernel o cargar Prisma Core.";
        } catch (OutOfMemoryError e) {
            result = "Memoria insuficiente para abrir la imagen.";
        } finally {
            running.set(false);
        }
        final String report = result == null ? "Fallo en la prueba de kernel" : result;
        host.runOnUiThread(() -> {
            if (host.isDestroyed() || host.isFinishing()) return;
            launch.setEnabled(true);
            if (!panel.isShowing()) return;
            done = true;
            clearConsole();
            Window window = panel.getWindow();
            if (window != null) window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            status.setText(report.contains("Prueba detenida") ? "Prueba detenida" : "Resultado del kernel");
            preview.setVisibility(View.GONE);
            preview.setText("");
            detail.setText(report);
            detail.setTextIsSelectable(true);
            action.setEnabled(true);
            action.setText("Cerrar");
            if (!extended && report.contains("Límite de instrucciones")) {
                boolean hasInit = busybox(host).isFile();
                note.setText(hasInit
                    ? "Elige una prueba con o sin initramfs o inicia una sesión de BusyBox amd64. La sesión es experimental y los archivos se pierden al salir."
                    : "La prueba extensa arranca sin disco ni sistema de archivos raíz. El kernel se detendrá al intentar montarlo.");
                longer.setVisibility(View.VISIBLE);
                if (hasInit) {
                    initButton.setVisibility(View.VISIBLE);
                    shellButton.setVisibility(View.VISIBLE);
                }
            } else note.setVisibility(View.GONE);
        });
    }

    void cancel() {
        cancelled = true;
        clearConsole();
        panel.dismiss();
    }
}
