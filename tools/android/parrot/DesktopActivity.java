package dev.prismaemu.linux;

import android.app.Activity;
import android.graphics.Color;
import android.os.Bundle;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;

public final class DesktopActivity extends Activity {
    private static final AtomicBoolean inUse=new AtomicBoolean();
    private final ArrayBlockingQueue<String> commands=new ArrayBlockingQueue<>(96);
    private volatile boolean closing;
    private volatile Process child;
    private Screen screen;
    private TextView status;

    private void send(String message) {
        if(message.indexOf('\n')<0 && message.indexOf('\r')<0 && message.length()<=2048)
            commands.offer(message);
    }

    private void action(LinearLayout row,String label,String command) {
        Button button=new Button(this);
        button.setText(label);
        button.setAllCaps(false);
        button.setOnClickListener(v->{if(command.equals("close")) finish(); else send(command);});
        row.addView(button);
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        if(!inUse.compareAndSet(false,true)) {finish();return;}
        LinearLayout page=new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setBackgroundColor(Color.rgb(9,18,29));
        page.setOnApplyWindowInsetsListener((v,i)->{
            v.setPadding(i.getSystemWindowInsetLeft(),i.getSystemWindowInsetTop(),
                i.getSystemWindowInsetRight(),i.getSystemWindowInsetBottom());
            return i;
        });
        HorizontalScrollView bar=new HorizontalScrollView(this);
        LinearLayout row=new LinearLayout(this);
        row.setGravity(Gravity.CENTER_VERTICAL);
        status=new TextView(this);
        status.setText("  Parrot   ·   XFCE    ");
        status.setTextColor(Color.rgb(110,232,200));
        row.addView(status);
        action(row,"Archivos","files");
        action(row,"Compartido","shared");
        action(row,"Editor","editor");
        action(row,"Terminal","term");
        action(row,"Intro","key Return");
        action(row,"Esc","key Escape");
        action(row,"Cambiar","key alt+Tab");
        action(row,"Cerrar escritorio","close");
        bar.addView(row);
        page.addView(bar);
        screen=new Screen(this,this::send);
        page.addView(screen,new LinearLayout.LayoutParams(-1,0,1));
        setContentView(page);
        new Thread(this::session,"prisma-desktop").start();
    }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        int code=event.getKeyCode();
        if(code==KeyEvent.KEYCODE_BACK || KeyEvent.isModifierKey(code) ||
           code==KeyEvent.KEYCODE_VOLUME_UP || code==KeyEvent.KEYCODE_VOLUME_DOWN)
            return super.dispatchKeyEvent(event);
        if(event.getAction()==KeyEvent.ACTION_UP)return true;
        if(event.getAction()!=KeyEvent.ACTION_DOWN)return super.dispatchKeyEvent(event);
        String name=null;
        switch(code) {
            case KeyEvent.KEYCODE_NUMPAD_ENTER:
            case KeyEvent.KEYCODE_ENTER: name="Return";break;
            case KeyEvent.KEYCODE_DEL: name="BackSpace";break;
            case KeyEvent.KEYCODE_TAB: name="Tab";break;
            case KeyEvent.KEYCODE_ESCAPE: name="Escape";break;
            case KeyEvent.KEYCODE_DPAD_UP: name="Up";break;
            case KeyEvent.KEYCODE_DPAD_DOWN: name="Down";break;
            case KeyEvent.KEYCODE_DPAD_LEFT: name="Left";break;
            case KeyEvent.KEYCODE_DPAD_RIGHT: name="Right";break;
            default:
                int value=event.getUnicodeChar();
                if((event.isCtrlPressed() || event.isAltPressed()) && code>=KeyEvent.KEYCODE_A && code<=KeyEvent.KEYCODE_Z)
                    name=Character.toString((char)('a'+code-KeyEvent.KEYCODE_A));
                else if(value>=32 && value<=0xffff) {send("text "+(char)value);return true;}
                else return super.dispatchKeyEvent(event);
        }
        send("key "+(event.isCtrlPressed()?"ctrl+":"")+(event.isAltPressed()?"alt+":"")+name);
        return true;
    }

    private void error(String text) {
        runOnUiThread(()->{if(!closing)status.setText("  "+text+"  ");});
    }

    private void session() {
        Thread writer=null,reader=null;
        try {
            File root=new File(getFilesDir(),"parrot");
            File buffer=new File(root,"tmp/prisma-ui/Xvfb_screen0");
            if(!new File(root,"usr/bin/Xvfb").isFile()) throw new IOException("Instala XFCE y Xvfb");
            if(buffer.exists()&&!buffer.delete()) throw new IOException("Pantalla en uso");
            String script;
            try(InputStream in=getAssets().open("desktop.sh")) {
                ByteArrayOutputStream data=new ByteArrayOutputStream();
                byte[] block=new byte[4096];
                int n;
                while((n=in.read(block))>0)data.write(block,0,n);
                script=data.toString("UTF-8");
            }
            Process p=Parrot.start(root,getApplicationInfo().nativeLibraryDir,"/bin/bash","-c",script);
            child=p;
            writer=new Thread(()->{
                try(BufferedWriter out=new BufferedWriter(new OutputStreamWriter(p.getOutputStream(),StandardCharsets.UTF_8))) {
                    while(true) {
                        String message=commands.take();
                        out.write(message);out.newLine();out.flush();
                        if(message.equals("close")) break;
                    }
                }catch(InterruptedException e){Thread.currentThread().interrupt();}
                catch(IOException e){p.destroy();}
            },"prisma-events");
            reader=new Thread(()->{
                try(InputStream stream=p.getInputStream()){
                    byte[] data=new byte[8192];
                    while(stream.read(data)>=0) { /* Drain guest diagnostics without retaining input. */ }
                } catch(IOException ignored) {}
            },"prisma-display-log");
            reader.start();
            writer.start();
            screen.render(buffer,p);
            if(!closing) error("Se cerró la pantalla de Linux");
        } catch(IOException e) {error(e.getMessage());}
        catch(InterruptedException e) {Thread.currentThread().interrupt();}
        finally {
            try {
                if(child!=null) {
                    if(closing && child.isAlive()) child.waitFor(4,TimeUnit.SECONDS);
                    if(child.isAlive()) child.destroy();
                    if(!child.waitFor(4,TimeUnit.SECONDS))child.destroyForcibly().waitFor();
                    child.getErrorStream().close();
                }
                if(writer!=null) {writer.interrupt();writer.join();}
                if(reader!=null) reader.join();
            } catch(IOException ignored) {}
            catch(InterruptedException e) {Thread.currentThread().interrupt();}
            finally {screen.close();inUse.set(false);}
        }
    }

    @Override protected void onDestroy() {
        closing=true;
        commands.clear();
        send("close");
        if(screen!=null)screen.close();
        super.onDestroy();
    }
}
