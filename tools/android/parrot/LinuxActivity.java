package dev.prismaemu.linux;

import android.app.Activity;
import android.graphics.Typeface;
import android.os.Bundle;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.widget.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.*;

public final class LinuxActivity extends Activity {
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private final ArrayBlockingQueue<String> input = new ArrayBlockingQueue<>(16);
    private volatile Process child;
    private volatile boolean stopping;
    private TextView output, state;
    private EditText line;
    private ScrollView scroll;
    private Button toggle;
    private final StringBuilder transcript = new StringBuilder();
    private Studio ui;
    private Button open;
    private Button resolution,profile;
    private boolean starting;
    private android.content.SharedPreferences settings() {
        return getSharedPreferences("display",0);
    }

    private void chooseProfile() {
        String[] profiles={"XFCE · ligero","KDE Plasma","Gráficos 3D de Linux"};
        new android.app.AlertDialog.Builder(this).setTitle("Escritorio y gráficos")
            .setItems(profiles,(dialog,index)->{
                if(index==2) {
                    boolean enabled=settings().getBoolean("virgl",false);
                    new android.app.AlertDialog.Builder(this).setTitle("Renderizado de aplicaciones")
                        .setSingleChoiceItems(new String[]{"Software","VirGL · experimental"},enabled?1:0,
                            (d,mode)->{settings().edit().putBoolean("virgl",mode==1).apply();d.dismiss();refreshDesktop();})
                        .show();
                    return;
                }
                if(index==1 && !new File(getFilesDir(),"parrot/usr/bin/plasmashell").isFile()) {
                    new android.app.AlertDialog.Builder(this).setTitle("Instalar KDE Plasma")
                        .setMessage("Descarga Plasma, Dolphin y Konsole. Reserva 2 GB y deja la terminal libre hasta que termine.")
                        .setPositiveButton("Instalar",(d,w)->send("export DEBIAN_FRONTEND=noninteractive; apt-get update && apt-get -y --no-remove --no-install-recommends install plasma-desktop kwin-x11 konsole dolphin xdg-utils libglib2.0-bin mesa-utils && echo 'Plasma instalado. Selecciona KDE Plasma.'"))
                        .setNegativeButton("Cancelar",null).show();
                    return;
                }
                settings().edit().putBoolean("plasma",index==1).apply();
                refreshDesktop();
            }).show();
    }

    // The dashboard can resume before X11 has released its files and processes.
    private static java.lang.ref.WeakReference<LinuxActivity> visible =
        new java.lang.ref.WeakReference<>(null);

    static void desktopClosed() {
        LinuxActivity dashboard=visible.get();
        if(dashboard!=null) dashboard.refreshDesktop();
    }

    @Override protected void onPause() {
        if(visible.get()==this) visible.clear();
        super.onPause();
    }

    @Override protected void onResume() {
        super.onResume();
        visible=new java.lang.ref.WeakReference<>(this);
        refreshDesktop();
    }

    private void refreshDesktop() {
        boolean active=DesktopActivity.active();
        if(open!=null)open.setText(active?"Volver al escritorio   →":"Abrir escritorio   →");
        if(resolution!=null)resolution.setEnabled(!active);
        if(profile!=null) {
            if(resolution!=null)profile.setText((settings().getBoolean("plasma",false)?"KDE Plasma":"XFCE")+
                (settings().getBoolean("virgl",false)?"   ·   VirGL":"   ·   Software")+"   ▾");
            profile.setEnabled(!active);
        }
    }


    private Button button(LinearLayout row,String label,Runnable action) {
        if(row.getChildCount()>0) ui.space(row,8);
        return ui.button(row,label,false,action);
    }

    private void app(LinearLayout row,Launch app) {
        Button b=button(row,app.title,()->desktop(app));
        b.setOnLongClickListener(v->{app.pin(this);return true;});
        ui.stretch(b);
    }

    private void layout() {
        open=null;resolution=null;profile=null;
        ui=new Studio(this);
        int width=getResources().getConfiguration().screenWidthDp;
        boolean wide=width>=850;
        int gutter=ui.dp(wide?28:12);
        LinearLayout page=ui.group(true,0);
        page.setBackgroundColor(Studio.NIGHT);
        page.setOnApplyWindowInsetsListener((v,i)->{
            v.setPadding(gutter+i.getSystemWindowInsetLeft(),i.getSystemWindowInsetTop()+ui.dp(12),
                gutter+i.getSystemWindowInsetRight(),i.getSystemWindowInsetBottom()+ui.dp(12));
            return i;
        });
        LinearLayout head=ui.group(false,0);
        ui.label(head,"PRISMA",18,Studio.WHITE,true).setLetterSpacing(.16f);
        ui.space(head,14);
        ui.stretch(ui.label(head,"Linux",18,Studio.MUTED,false));
        Button probe=ui.button(head,"CPU x86-64",false,()->{});
        if(KernelProbe.available(this)){
            ui.space(head,8);
            Button kernel=ui.button(head,"Kernel amd64",false,()->{});
            kernel.setOnClickListener(v->showKernel(kernel,false));
        }
        probe.setOnClickListener(v->CpuProbe.start(this,probe));
        ui.space(head,12);
        state=ui.label(head,"Preparando",14,Studio.MINT,true);
        state.setBackground(ui.panel(0xff103231,16));
        state.setPadding(ui.dp(16),ui.dp(9),ui.dp(16),ui.dp(9));
        page.addView(head);
        ui.space(page,16);
        LinearLayout body=ui.group(!wide,0);
        page.addView(body,new LinearLayout.LayoutParams(-1,0,1));
        LinearLayout card=ui.group(true,0);
        card.setBackground(ui.panel(Studio.CARD,24));
        card.setClipToOutline(true);
        if(wide) {
            ScrollView left=new ScrollView(this);
            left.setFillViewport(true);
            left.addView(card);
            body.addView(left,ui.dp(Math.min(480,width*37/100)),-1);
            card.addView(new Studio.Sky(this),new LinearLayout.LayoutParams(-1,ui.dp(135),1));
            LinearLayout info=ui.group(true,24);
            card.addView(info);
            ui.label(info,"ARM64   /   PRoot",12,Studio.MINT,true).setLetterSpacing(.12f);
            ui.space(info,6);
            ui.label(info,"Parrot OS",36,Studio.WHITE,true);
            ui.space(info,8);
            profile=ui.button(null,"Escritorio",false,this::chooseProfile);
            info.addView(profile,-1,ui.dp(48));
            ui.space(info,12);
            android.content.SharedPreferences prefs=getSharedPreferences("display",0);
            android.graphics.Point size=Screen.displaySize(this);
            String[] names={"Automática  ·  "+size.x+" × "+size.y,
                "Alta  ·  1920 × 1200","Fluido  ·  1280 × 800"};
            resolution=ui.button(null,names[prefs.getInt("mode",0)],false,()->
                new android.app.AlertDialog.Builder(this).setTitle("Resolución del escritorio")
                    .setSingleChoiceItems(names,prefs.getInt("mode",0),(d,index)->{
                        prefs.edit().putInt("mode",index).apply();
                        resolution.setText(names[index]+"   ▾");
                        d.dismiss();
                    }).show());
            resolution.setText(names[prefs.getInt("mode",0)]+"   ▾");
            resolution.setTextColor(Studio.MINT);
            info.addView(resolution,-1,-2);
            ui.space(info,20);
            open=ui.button(info,"Abrir escritorio   →",true,()->desktop(Launch.DESKTOP));
            open.setLayoutParams(
                new LinearLayout.LayoutParams(-1,ui.dp(55)));
            ui.space(info,24);
            ui.label(info,"Accesos directos",17,Studio.WHITE,true);
            ui.space(info,12);
            LinearLayout first=ui.group(false,0),second=ui.group(false,0);
            info.addView(first);
            ui.space(info,8);
            info.addView(second);
            app(first,Launch.FILES);
            app(first,Launch.TERM);
            app(first,Launch.WEB);
            app(second,Launch.CODE);
            app(second,Launch.WRITER);
            app(second,Launch.CALC);
            ui.space(info,10);
            ui.label(info,"Mantén pulsado para añadir a Inicio.",13,Studio.MUTED,false);
            ui.space(info,10);
            ui.button(info,"Instalar o actualizar aplicaciones",false,this::suite)
                .setLayoutParams(new LinearLayout.LayoutParams(-1,ui.dp(48)));
        } else {
            body.addView(card,-1,-2);
            LinearLayout slim=ui.group(false,8);
            card.addView(slim);
            ui.stretch(ui.label(slim,"Parrot · ARM64 · PRoot",18,Studio.WHITE,true));
            profile=ui.button(slim,"Perfil",false,this::chooseProfile);
            ui.button(slim,"Firefox ESR",false,()->desktop(Launch.WEB));
            ui.button(slim,"Apps",false,this::suite);
            ui.space(slim,6);
            ui.button(slim,"Escritorio",true,()->desktop(Launch.DESKTOP));
        }
        ui.space(body,wide?24:10);
        LinearLayout console=ui.group(true,wide?20:10);
        body.addView(console,new LinearLayout.LayoutParams(wide?0:-1,wide?-1:0,1));
        console.setBackground(ui.panel(Studio.CARD,24));
        LinearLayout bar=ui.group(false,0);
        ui.label(bar,">_",20,Studio.MINT,true).setTypeface(Typeface.MONOSPACE);
        ui.space(bar,12);
        ui.stretch(ui.label(bar,"Consola Bash",20,Studio.WHITE,true));
        toggle=ui.button(bar,"Cerrar",false,()->{if(child!=null)send("exit");else if(!stopping)start();});
        console.addView(bar);
        ui.space(console,12);
        scroll=new ScrollView(this);
        scroll.setBackground(ui.panel(0xff081422,16));
        output=new TextView(this);
        output.setTextIsSelectable(true);
        output.setTypeface(Typeface.MONOSPACE);
        output.setTextSize(wide?16:13);
        output.setLineSpacing(ui.dp(3),1);
        output.setPadding(ui.dp(17),ui.dp(17),ui.dp(17),ui.dp(17));
        output.setTextColor(0xffd0e5f6);
        scroll.addView(output);
        console.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        ui.space(console,12);
        HorizontalScrollView shortcuts=new HorizontalScrollView(this);
        LinearLayout keys=ui.group(false,0);
        button(keys,"Listar",()->send("ls -la"));
        button(keys,"Inicio",()->send("cd ~"));
        button(keys,"Compartido",()->send("cd ~/Compartido && ls -la"));
        button(keys,"Sistema",()->send("cat /etc/os-release && dpkg --print-architecture"));
        button(keys,"Disco",()->send("df -h ."));
        button(keys,"Detener",()->{
            if(child!=null)new android.app.AlertDialog.Builder(this)
                .setMessage("Se interrumpirá la orden en curso. ¿Detener Bash?")
                .setPositiveButton("Detener",(d,w)->stop()).setNegativeButton("Cancelar",null).show();
        }).setTextColor(0xffffb5ae);
        shortcuts.addView(keys);
        console.addView(shortcuts);
        ui.space(console,12);
        LinearLayout entry=ui.group(false,6);
        entry.setBackground(ui.panel(Studio.NIGHT,16));
        ui.label(entry,"  $ ",18,Studio.MINT,true);
        line=new EditText(this);
        line.setHint("Comando de Bash");
        line.setTextColor(Studio.WHITE);
        line.setHintTextColor(Studio.MUTED);
        line.setBackground(null);
        line.setTextSize(16);
        line.setSingleLine(true);
        line.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        line.setImeOptions(EditorInfo.IME_ACTION_SEND);
        line.setOnEditorActionListener((v,id,key)->{
            if(id==EditorInfo.IME_ACTION_SEND || (key!=null && key.getKeyCode()==KeyEvent.KEYCODE_ENTER)) {
                if(key==null || key.getAction()==KeyEvent.ACTION_DOWN) submit();
                return true;
            }
            return false;
        });
        entry.addView(line,new LinearLayout.LayoutParams(0,ui.dp(48),1));
        ui.button(entry,"Enviar",true,this::submit);
        console.addView(entry);
        setContentView(page);
        refreshDesktop();
    }

    @Override public void onConfigurationChanged(android.content.res.Configuration config) {
        super.onConfigurationChanged(config);
        String draft=line.getText().toString();
        CharSequence title=state.getText(),action=toggle.getText();
        boolean enabled=toggle.isEnabled();
        layout();
        line.setText(draft);
        state.setText(title);
        toggle.setText(action);
        toggle.setEnabled(enabled);
        output.setText(transcript);
        scroll.post(()->scroll.fullScroll(View.FOCUS_DOWN));
    }

    private void suite() {
        new android.app.AlertDialog.Builder(this)
            .setTitle("Aplicaciones de Parrot")
            .setMessage("Echo, Firefox ESR, NetSurf, LibreOffice, Geany, PDF y utilidades XFCE. Reserva 3 GB. Usa una terminal en reposo y deja abierta la app.")
            .setPositiveButton("Instalar",(d,w)->send(
                "export DEBIAN_FRONTEND=noninteractive; apt-get update && apt-get -y --no-remove --no-install-recommends install "+
                "firefox-esr netsurf-gtk wmctrl x11-xserver-utils xfce4-appfinder xfce4-whiskermenu-plugin xfce4-taskmanager xfce4-screenshooter xfce4-places-plugin xfce4-notifyd ristretto thunar-archive-plugin engrampa atril fonts-cantarell parrot-wallpapers echo-themes-xfce libreoffice-writer libreoffice-calc libreoffice-impress libreoffice-gtk3 libreoffice-l10n-es git geany curl unzip zip && echo 'Aplicaciones instaladas.'"))
            .setNegativeButton("Cancelar",null).show();
    }

    @Override public void onCreate(Bundle savedState) {
        super.onCreate(savedState);
        layout();
        getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        Launch.publish(this);
        if(!new File(getFilesDir(),"parrot/usr/bin/bash").isFile())start();
        else {
            state.setText("●   Parrot listo");
            toggle.setText("Abrir Bash");
            display("Parrot OS   ·   ARM64   ·   PRoot\n\nEscribe una orden o pulsa Abrir Bash para iniciar la terminal.\nLos archivos se conservan en tu perfil local.\n");
        }
        if(Launch.from(getIntent())==Launch.WEB)desktop(Launch.WEB);
    }
    @Override protected void onNewIntent(android.content.Intent intent) {
        super.onNewIntent(intent);
        if(Launch.from(intent)==Launch.WEB)desktop(Launch.WEB);
    }
    private void desktop(Launch app) {
        File base=new File(getFilesDir(),"parrot/usr/bin");
        boolean ready=true;
        for(String command:new String[]{"Xvfb","xfdesktop","xfwm4","xfce4-panel","xdotool","python3","thunar","mousepad"})
            ready &= new File(base,command).isFile();
        if(ready && (((app==Launch.WRITER || app==Launch.CALC) && !new File(base,"libreoffice").isFile()) ||
           (app==Launch.CODE && !new File(base,"geany").isFile()))) {
            suite();
        } else if(ready) {
            startActivity(app.intent(this));
        } else if(!stopping) {
            new android.app.AlertDialog.Builder(this)
                .setTitle("Preparar escritorio XFCE")
                .setMessage("Se descargarán paquetes de Parrot. Reserva 2 GB y mantén abierta la terminal sin otra orden en curso.")
                .setPositiveButton("Instalar",(dialog,which)->send(
                    "export DEBIAN_FRONTEND=noninteractive; dpkg --configure -a && apt-get update && "+
                    "apt-get -y --no-remove --no-install-recommends install python3 xdg-utils libglib2.0-bin mesa-utils wmctrl x11-xserver-utils xfce4-appfinder xvfb xauth xdotool x11-utils xfce4-panel xfwm4 xfdesktop4 xfce4-settings xfce4-session thunar xfce4-terminal dbus-x11 fonts-dejavu-core mousepad locales "+
                    "&& localedef --no-archive -i es_MX -f UTF-8 es_MX.UTF-8 && echo 'XFCE listo. Pulsa Escritorio XFCE.'"))
                .setNegativeButton("Cancelar",null).show();
        } else Toast.makeText(this,"Espera a que se abra Bash",Toast.LENGTH_SHORT).show();
    }

    private void submit() {
        String command=line.getText().toString();
        if(send(command)) line.setText("");
    }
    private boolean send(String command) {
        if(child==null && !starting && !stopping) start();
        if(stopping || command.length()>4096 || !input.offer(command)) {
            Toast.makeText(this,"Terminal ocupada o cerrada",Toast.LENGTH_SHORT).show();
            return false;
        }
        return true;
    }
    private void stop() {
        stopping=true;
        Process p=child;
        if(p!=null) p.destroy();
    }
    private final StringBuilder pending = new StringBuilder();
    private boolean scheduled;
    private static void append(StringBuilder buf, String text) {
        buf.append(text);
        if(buf.length()>32768) buf.delete(0,buf.length()-32768);
    }
    private void display(String chunk) {
        synchronized(pending) {
            append(pending,chunk.replace("\r",""));
            if(scheduled) return;
            scheduled=true;
        }
        runOnUiThread(()->{
            if(isDestroyed())return;
            synchronized(pending) {
                append(transcript,pending.toString());
                pending.setLength(0);
                scheduled=false;
            }
            output.setText(transcript);
            scroll.post(()->scroll.fullScroll(View.FOCUS_DOWN));
        });
    }
    private void start() {
        if(starting||child!=null)return;
        starting=true;
        toggle.setEnabled(false);
        state.setText("Preparando Parrot");
        stopping=false;
        input.clear();
        transcript.setLength(0);
        output.setText("");
        worker.execute(this::run);
    }
    private void run() {
        Thread writer=null;
        GuestNetwork network=null;
        try {
            File root=new File(getFilesDir(),"parrot");
            if(!root.exists()) display("Extrayendo Parrot ARM64 en la tableta. El primer inicio puede tardar un minuto.\n");
            Provision.ensure(this,root,()->stopping);
            network=new GuestNetwork(this,root);
            if(!network.update()) display("DNS de Linux no disponible. Revisa la conexión antes de navegar.\n");
            Documents.directory(this);
            Process process=Parrot.start(root,getApplicationInfo().nativeLibraryDir,
                "/usr/bin/script","-qefc",
                ". /etc/os-release; echo \"$PRETTY_NAME   ·   $(dpkg --print-architecture)\"; echo \"Carpeta personal   $HOME\"; echo; exec bash --noprofile --norc -i","/dev/null");
            child=process;
            if(stopping) process.destroy();
            runOnUiThread(()->{
                state.setText("●   Bash activo");
                toggle.setText("Cerrar");
                toggle.setEnabled(true);
            });
            writer=new Thread(()->{
                try(BufferedWriter sink=new BufferedWriter(new OutputStreamWriter(process.getOutputStream(),StandardCharsets.UTF_8))) {
                    while(!stopping) {
                        String command=input.take();
                        sink.write(command);
                        sink.newLine();
                        sink.flush();
                    }
                } catch(InterruptedException e) { Thread.currentThread().interrupt(); }
                catch(IOException ignored) { process.destroy(); }
            },"prisma-linux-stdin");
            writer.start();
            try(Reader reader=new InputStreamReader(process.getInputStream(),StandardCharsets.UTF_8)) {
                char[] buffer=new char[4096];
                int n;
                while((n=reader.read(buffer))>0) display(new String(buffer,0,n));
            }
            display("\nSalida "+process.waitFor()+"\n");
        } catch(IOException e) { display(e.getMessage()+"\n"); }
        catch(InterruptedException e) { Thread.currentThread().interrupt(); }
        finally {
            if(network!=null)network.close();
            Process p=child;
            if(p!=null) {
                p.destroy();
                try {
                    if(!p.waitFor(3,TimeUnit.SECONDS)) p.destroyForcibly().waitFor();
                    p.getErrorStream().close();
                    p.getOutputStream().close();
                } catch(IOException ignored) {}
                catch(InterruptedException e) { Thread.currentThread().interrupt(); }
            }
            if(writer!=null) {
                writer.interrupt();
                try {writer.join();} catch(InterruptedException e) {Thread.currentThread().interrupt();}
            }
            child=null;
            runOnUiThread(()->{
                starting=false;stopping=false;
                state.setText("Sesión cerrada");
                toggle.setText("Abrir Bash");
                toggle.setEnabled(true);
            });
        }
    }
    private KernelProbe kernelProbe;

    void showKernel(Button launch, boolean extended) {
        showKernel(launch, extended, false);
    }

    void showKernel(Button launch, boolean extended, boolean withInit) {
        kernelProbe = new KernelProbe(this, launch, extended, withInit);
        kernelProbe.start();
    }

    @Override protected void onStop() {
        if (kernelProbe != null) {
            kernelProbe.cancel();
            kernelProbe = null;
        }
        super.onStop();
    }

    @Override public void onDestroy() {
        stop();
        worker.shutdown();
        super.onDestroy();
    }
}
