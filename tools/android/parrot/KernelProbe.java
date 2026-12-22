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
    private final boolean extended, withInit;
    private static final int BUSYBOX_SIZE = 2193272;
    private final Dialog panel;
    private final TextView status, detail, note, preview;
    private String pendingPreview;
    private final Button action, longer, initButton;
    private volatile boolean cancelled;
    private boolean done;
    private long start, lastRefresh;

    private native String run(byte[] image, boolean extended, byte[] busybox);

    private static File busybox(Activity host) {
        return new File(host.getNoBackupFilesDir(), "busybox-amd64");
    }

    private static File kernel(Activity host) {
        return new File(host.getNoBackupFilesDir(), "parrot-7.5-amd64.vmlinuz");
    }

    static boolean available(Activity host) {
        return kernel(host).isFile();
    }

    KernelProbe(LinuxActivity host, Button launch, boolean extended, boolean withInit) {
        this.withInit = withInit;
        this.host = host;
        this.launch = launch;
        this.extended = extended;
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
            ? (withInit ? "Initramfs de diagnóstico con BusyBox amd64. Sin disco."
                : "La prueba puede tardar varios minutos. Puedes detenerla en cualquier momento.")
            : "Prueba breve del descompresor. El escritorio ARM64 se mantiene separado.",
            14, Studio.MUTED, false);
        preview = ui.label(card, "", 13, Studio.MINT, false);
        preview.setTypeface(android.graphics.Typeface.MONOSPACE);
        preview.setTextDirection(View.TEXT_DIRECTION_LTR);
        preview.setPadding(0, ui.dp(12), 0, 0);
        preview.setMaxLines(9);
        preview.setVisibility(View.GONE);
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
            host.showKernel(launch, true);
        });
        longer.setVisibility(View.GONE);
        initButton = ui.button(card, "Probar con initramfs", false, () -> {
            panel.dismiss();
            host.showKernel(launch, true, true);
        });
        initButton.setVisibility(View.GONE);
        panel.setContentView(scroll);
    }

    private void actionStopping() {
        action.setEnabled(false);
        action.setText("Deteniendo…");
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
        return run(bytes, extended, binary);
    }

    // Called synchronously from the Rust worker between complete instructions.
    private boolean progress(long steps, long pc, long jit, long bytes, String serial) {
        if (cancelled) return false;
        if (serial != null) pendingPreview = serial;
        long now = SystemClock.elapsedRealtime();
        // Keep accessibility announcements stable while polling cancellation more often.
        if (steps != 0 && now - lastRefresh < 1600) return true;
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
            status.setText(extended ? "Prueba extensa en curso" : "Ejecutando el kernel");
            detail.setText(text + sample);
            if (lines != null && !lines.isEmpty()) {
                preview.setText("COM1   /   Linux amd64\n" + lines);
                preview.setVisibility(View.VISIBLE);
            }
        });
        return !cancelled;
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
                    ? "Para probar el arranque con BusyBox amd64, elige «Probar con initramfs». La prueba extensa arranca sin disco ni sistema de archivos raíz."
                    : "La prueba extensa arranca sin disco ni sistema de archivos raíz. El kernel se detendrá al intentar montarlo.");
                longer.setVisibility(View.VISIBLE);
                if (hasInit) initButton.setVisibility(View.VISIBLE);
            } else note.setVisibility(View.GONE);
        });
    }

    void cancel() {
        cancelled = true;
        panel.dismiss();
    }
}
