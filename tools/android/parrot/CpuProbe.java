package dev.prismaemu.linux;

import android.app.Activity;
import android.app.AlertDialog;
import android.widget.Button;

final class CpuProbe {
    private CpuProbe() {}

    // No intent extras or files can select the code executed by this diagnostic.
    private static native String run();

    static void start(Activity host, Button button) {
        button.setEnabled(false);
        new Thread(() -> {
            String result;
            try {
                System.loadLibrary("prisma_system");
                result=run();
            } catch (LinkageError e) {
                result="No se pudo cargar el motor ARM64 de Prisma.";
            }
            final String report=result;
            host.runOnUiThread(() -> {
                if(host.isDestroyed() || host.isFinishing())return;
                button.setEnabled(true);
                new AlertDialog.Builder(host)
                    .setTitle("Prisma Core · Diagnóstico x86-64")
                    .setMessage(report)
                    .setPositiveButton("Cerrar",null)
                    .show();
            });
        },"prisma-cpu-probe").start();
    }
}
