package dev.prismaemu.linux;

import android.app.Activity;
import android.app.AlertDialog;
import android.widget.Button;

import java.io.DataInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.util.concurrent.atomic.AtomicBoolean;

final class KernelProbe {
    private static final int SIZE = 14328320;
    private static final AtomicBoolean running = new AtomicBoolean();

    private KernelProbe() {}

    private static native String run(byte[] image);

    private static File kernel(Activity host) {
        return new File(host.getNoBackupFilesDir(), "parrot-7.5-amd64.vmlinuz");
    }

    static boolean available(Activity host) {
        return kernel(host).isFile();
    }

    private static String execute(File file) throws IOException {
        if (file.length() != SIZE) return "Tamaño incorrecto del kernel de laboratorio.";
        byte[] bytes = new byte[SIZE];
        try (DataInputStream input = new DataInputStream(new FileInputStream(file))) {
            input.readFully(bytes);
            if (input.read() != -1) return "La imagen cambió durante la lectura.";
        }
        System.loadLibrary("prisma_system");
        // The Rust loader verifies the hash of this exact snapshot before decoding.
        return run(bytes);
    }

    static void start(Activity host, Button button) {
        if (!running.compareAndSet(false, true)) return;
        button.setEnabled(false);
        new Thread(() -> {
            String result;
            try {
                result = execute(kernel(host));
            } catch (IOException | LinkageError e) {
                result = "No se pudo leer el kernel o cargar Prisma Core.";
            } catch (OutOfMemoryError e) {
                result = "Memoria insuficiente para abrir la imagen.";
            } finally {
                running.set(false);
            }
            final String report = result;
            host.runOnUiThread(() -> {
                if (host.isDestroyed() || host.isFinishing()) return;
                button.setEnabled(true);
                new AlertDialog.Builder(host)
                    .setTitle("Prisma Core · Prueba de kernel")
                    .setMessage(report)
                    .setPositiveButton("Cerrar", null)
                    .show();
            });
        }, "prisma-kernel").start();
    }
}
