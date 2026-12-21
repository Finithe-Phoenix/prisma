package dev.prismaemu.linux;

import android.content.Context;
import android.graphics.*;
import android.view.*;
import java.io.*;
import java.nio.ByteBuffer;
import java.util.function.Consumer;

final class Screen extends View {
    static final int W=1280, H=800;
    private final Bitmap image=Bitmap.createBitmap(W,H,Bitmap.Config.ARGB_8888);
    private final Paint paint=new Paint(Paint.FILTER_BITMAP_FLAG);
    private final RectF box=new RectF();
    private final Consumer<String> input;
    private float startX,startY;
    private boolean dragging;
    private volatile boolean closed;

    Screen(Context context,Consumer<String> input) {
        super(context);
        this.input=input;
        setContentDescription("Escritorio de Parrot");
        // The desktop activity uses a software canvas so drawBitmap finishes before reuse.
        image.setHasAlpha(false);
        paint.setColorFilter(new ColorMatrixColorFilter(new float[]{
            0,0,1,0,0, 0,1,0,0,0, 1,0,0,0,0, 0,0,0,0,255}));
    }

    void close() {
        synchronized(image) {
            closed=true;
            if(!image.isRecycled()) image.recycle();
        }
    }

    @Override protected void onDraw(Canvas canvas) {
        if(closed) return;
        float scale=Math.min(getWidth()/(float)W,getHeight()/(float)H);
        float l=(getWidth()-W*scale)/2, t=(getHeight()-H*scale)/2;
        box.set(l,t,l+W*scale,t+H*scale);
        synchronized(image) {canvas.drawBitmap(image,null,box,paint);}
    }

    void render(File file, Process process) throws IOException, InterruptedException {
        final int size=W*H*4;
        while(!closed && process.isAlive() && file.length()<size+100) Thread.sleep(150);
        if(closed || !process.isAlive()) return;
        try(RandomAccessFile fd=new RandomAccessFile(file,"r")) {
            byte[] header=new byte[100];
            fd.readFully(header);
            ByteBuffer xwd=ByteBuffer.wrap(header);
            int offset=xwd.getInt(0)+12*xwd.getInt(76);
            if(xwd.getInt(4)!=7 || xwd.getInt(16)!=W || xwd.getInt(20)!=H ||
               xwd.getInt(44)!=32 || xwd.getInt(48)!=W*4 ||
               offset<100 || offset>65536 || fd.length()<offset+size) {
                throw new IOException("Formato de pantalla XWD incompatible");
            }
            byte[] raw=new byte[size];
            ByteBuffer pixels=ByteBuffer.wrap(raw);
            while(!closed && process.isAlive() && !Thread.currentThread().isInterrupted()) {
                if(getWindowVisibility()==VISIBLE) {
                    fd.seek(offset);
                    fd.readFully(raw);
                    pixels.rewind();
                    synchronized(image) {
                        if(closed) return;
                        image.copyPixelsFromBuffer(pixels);
                    }
                    postInvalidateOnAnimation();
                }
                Thread.sleep(85);
            }
        }
    }

    private String point(float x,float y) {
        int px=(int)((x-box.left)*W/box.width()),py=(int)((y-box.top)*H/box.height());
        return Math.max(0,Math.min(W-1,px))+" "+Math.max(0,Math.min(H-1,py));
    }

    @Override public boolean onGenericMotionEvent(MotionEvent e) {
        if(e.getActionMasked()==MotionEvent.ACTION_SCROLL) {
            input.accept(e.getAxisValue(MotionEvent.AXIS_VSCROLL)>0?"wheel 4":"wheel 5");
            return true;
        }
        return super.onGenericMotionEvent(e);
    }

    @Override public boolean onTouchEvent(MotionEvent e) {
        float x=e.getX(),y=e.getY();
        switch(e.getActionMasked()) {
        case MotionEvent.ACTION_DOWN:
            if(!box.contains(x,y)) return false;
            startX=x;startY=y;dragging=false;
            break;
        case MotionEvent.ACTION_MOVE:
            if(!dragging && Math.hypot(x-startX,y-startY)>18) {
                dragging=true;
                input.accept("down "+point(startX,startY));
            }
            break;
        case MotionEvent.ACTION_CANCEL:
        case MotionEvent.ACTION_UP:
            if(dragging) input.accept("up "+point(x,y));
            else if(e.getActionMasked()==MotionEvent.ACTION_UP)
                input.accept((e.getEventTime()-e.getDownTime()>550?"menu ":"tap ")+point(x,y));
            dragging=false;
            break;
        }
        return true;
    }
}
