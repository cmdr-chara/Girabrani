package dev.cmdrchara.girabrani

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.graphics.Typeface
import android.util.Half
import android.view.View
import android.widget.LinearLayout
import android.widget.SeekBar
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt

/** The song's cover over the whole screen, and the two views of it that glass looks through. */
internal class LockPaper(context: Context) : View(context) {
    private var sharp: Bitmap = Bitmap.createBitmap(intArrayOf(0xFF2A2A30.toInt()), 1, 1, Bitmap.Config.ARGB_8888)
    private var soft: Bitmap = sharp
    private var sharpShader = shader(sharp)
    private var softShader = shader(soft)
    private val picture = Paint()
    private val shade = Paint()
    var light = Color.WHITE
        private set

    init {
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    private fun shader(image: Bitmap) = BitmapShader(image, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP)
        .apply { filterMode = BitmapShader.FILTER_MODE_LINEAR }

    fun show(image: Bitmap?) {
        image ?: return
        sharp = image
        soft = blurred(image)
        sharpShader = shader(sharp)
        softShader = shader(soft)
        val mean = Bitmap.createScaledBitmap(soft, 1, 1, true).getPixel(0, 0)
        val lift = { c: Int -> (c + (255 - c) * 0.72f).toInt() }
        light = Color.rgb(lift(Color.red(mean)), lift(Color.green(mean)), lift(Color.blue(mean)))
        place()
        invalidate()
    }

    private fun blurred(image: Bitmap): Bitmap {
        val side = 48
        var pixels = IntArray(side * side)
        Bitmap.createScaledBitmap(image, side, side, true)
            .copy(Bitmap.Config.ARGB_8888, false).getPixels(pixels, 0, side, 0, 0, side, side)
        repeat(3) { pixels = smooth(smooth(pixels, side, 1), side, side) }
        return Bitmap.createBitmap(pixels, side, side, Bitmap.Config.ARGB_8888)
    }

    private fun smooth(from: IntArray, side: Int, step: Int): IntArray = IntArray(from.size) { i ->
        val at = if (step == 1) i % side else i / side
        var r = 0; var g = 0; var b = 0
        for (d in -2..2) {
            val c = from[i + ((at + d).coerceIn(0, side - 1) - at) * step]
            r += Color.red(c); g += Color.green(c); b += Color.blue(c)
        }
        Color.rgb(r / 5, g / 5, b / 5)
    }

    private fun fit(shader: BitmapShader, image: Bitmap) {
        val scale = max(width / image.width.toFloat(), height / image.height.toFloat())
        shader.setLocalMatrix(Matrix().apply {
            setScale(scale, scale)
            postTranslate((width - image.width * scale) / 2, (height - image.height * scale) / 2)
        })
    }

    private fun place() {
        if (width == 0 || height == 0) return
        fit(sharpShader, sharp)
        fit(softShader, soft)
        picture.shader = sharpShader
        shade.shader = LinearGradient(
            0f, 0f, 0f, height.toFloat(),
            intArrayOf(0x52000000, 0x10000000, 0x00000000, 0x6B000000),
            floatArrayOf(0f, 0.34f, 0.55f, 1f), Shader.TileMode.CLAMP,
        )
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) = place()

    override fun onDraw(canvas: Canvas) {
        canvas.drawPaint(picture)
        canvas.drawPaint(shade)
    }

    /** Hands both views to `glass`, which draws `view` in the screen's coordinates. */
    fun behind(glass: RuntimeShader, view: View) {
        val here = IntArray(2)
        val mine = IntArray(2)
        view.getLocationInWindow(here)
        getLocationInWindow(mine)
        glass.setInputShader("sharp", sharpShader)
        glass.setInputShader("soft", softShader)
        glass.setFloatUniform("origin", (here[0] - mine[0]).toFloat(), (here[1] - mine[1]).toFloat())
        glass.setFloatUniform("screen", height.toFloat())
        glass.setFloatUniform("unit", resources.displayMetrics.density)
    }
}

/** Bends the cover at the rim as Girabrani's own glass does; see `glass.wgsl`. Distances are in dp. */
private const val OPTICS = """
uniform shader sharp;
uniform shader soft;
uniform float2 origin;
uniform float screen;
uniform float unit;

float luma(float3 c) { return dot(c, float3(0.2126, 0.7152, 0.0722)); }

float3 shaded(float3 c, float y) {
    float at = y / screen;
    float dim = mix(0.32, 0.06, clamp(at / 0.34, 0.0, 1.0));
    dim = mix(dim, 0.42, clamp((at - 0.55) / 0.45, 0.0, 1.0));
    return c * (1.0 - dim);
}

// `outward` points out of the glass, `depth` is how far in the pixel lies.
float3 through(float2 p, float2 outward, float depth, float reach, float push, float haze) {
    float fold = clamp(1.0 - depth / reach, 0.0, 1.0);
    float2 bent = p + origin - outward * push * unit * (1.0 - sqrt(max(1.0 - fold * fold, 0.0)));
    float3 seen = mix(sharp.eval(bent).rgb, soft.eval(bent).rgb, haze);
    seen = shaded(seen, bent.y);
    return clamp(1.0585 * seen + 0.1255 - 0.1055 * luma(seen), 0.0, 1.0);
}

float rim(float2 outward, float depth, float wide) {
    float facing = dot(outward, normalize(float2(-0.55, -1.0)));
    return exp(-pow(max(depth, 0.0) / wide, 1.4)) * (0.22 + 0.78 * facing * facing);
}
"""

/** Hours and minutes in glass, filling with light as the song goes on. */
internal class LockClock(context: Context, private val paper: LockPaper) : View(context) {
    private companion object {
        const val PAD = 14f
        // Rounds the letters' corners and thickens them a little, as if poured.
        const val SWELL = 1.6f
        const val GLASS = OPTICS + """
uniform shader field;
uniform float2 size;
uniform float2 ink;
uniform float level;
uniform float phase;
uniform float grid;
layout(color) uniform half4 light;

half4 main(float2 p) {
    float4 f = field.eval(p / grid);
    float depth = f.x;
    float2 outward = f.yz / max(length(f.yz), 0.001);
    float shadow = 0.30 * exp(-max(-field.eval((p - float2(0.0, 3.0 * unit)) / grid).x, 0.0) / 3.4);
    float cover = clamp(depth * unit + 0.5, 0.0, 1.0);
    if (cover <= 0.0) return half4(0.0, 0.0, 0.0, half(shadow));

    float3 glass = through(p, outward, depth, 11.0, 34.0, 0.25);
    glass = mix(glass, float3(1.0), 0.10);
    float x = p.x / unit;
    float swell = 2.6 * sin(x * 0.21 + phase) + 1.1 * sin(x * 0.083 - phase * 0.6);
    // Flat when empty or full, so the first and last seconds don't spill.
    float line = mix(ink.y, ink.x, level) / unit + swell * smoothstep(0.0, 0.04, level) * smoothstep(1.0, 0.96, level);
    float under = p.y / unit - line;
    float lit = clamp(under * unit + 0.5, 0.0, 1.0);
    float3 glow = mix(light.rgb, float3(1.0), 0.42 + 0.38 * exp(-max(under, 0.0) / 26.0));
    glass = mix(glass, mix(glass, glow, 0.86), lit);
    // The liquid's surface.
    glass += 0.5 * exp(-abs(under) / 1.1) * step(0.004, level);
    glass += rim(outward, depth, 1.7) * mix(0.75, 0.5, lit);
    glass -= 0.10 * exp(-depth / 5.0) * lit * max(outward.y, 0.0);
    float alpha = 1.0 - (1.0 - shadow) * (1.0 - cover);
    return half4(half3(clamp(glass, 0.0, 1.0) * cover), half(alpha));
}
"""
    }

    private val unit = resources.displayMetrics.density
    private val glass = RuntimeShader(GLASS)
    private val paint = Paint().apply { shader = glass }
    private val letters = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.create(Typeface.DEFAULT, 800, false)
        fontFeatureSettings = "tnum"
        letterSpacing = -0.03f
    }
    private var time = ""
    private var ready = false
    private var level = 0f
    private var shownLevel = -1f
    private var moving = false
    private var phase = 0f
    private var last = 0L

    fun show(text: String, spoken: String) {
        if (text == time) return
        time = text
        contentDescription = spoken
        ready = false
        invalidate()
    }

    fun fill(fraction: Float, playing: Boolean) {
        level = fraction.coerceIn(0f, 1f)
        moving = playing && ValueAnimator.areAnimatorsEnabled()
        if (shownLevel < 0) shownLevel = level
        invalidate()
    }

    override fun onMeasure(width: Int, height: Int) {
        val wide = MeasureSpec.getSize(width)
        setMeasuredDimension(wide, min((wide * 0.44f).toInt(), (190 * unit).toInt()))
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        ready = false
    }

    override fun onDraw(canvas: Canvas) {
        if (time.isEmpty() || width == 0) return
        if (!ready) cast()
        val now = System.nanoTime()
        val passed = if (last == 0L) 0f else ((now - last) / 1e9f).coerceAtMost(0.1f)
        last = now
        val settling = kotlin.math.abs(level - shownLevel) > 0.0005f
        shownLevel += (level - shownLevel) * if (moving) min(passed * 6f, 1f) else 1f
        if (moving) phase = (phase + passed * 1.5f) % (20 * PI.toFloat())
        paper.behind(glass, this)
        glass.setFloatUniform("size", width.toFloat(), height.toFloat())
        glass.setFloatUniform("level", shownLevel)
        glass.setFloatUniform("phase", phase)
        glass.setColorUniform("light", paper.light)
        canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), paint)
        if (moving || (settling && passed > 0)) postInvalidateOnAnimation() else last = 0
    }

    /** Measures how far each point lies from the letters' edge, and which way out is. */
    private fun cast() {
        ready = true
        val grid = max(1f, unit / 1.3f)
        val w = (width / grid).toInt()
        val h = (height / grid).toInt()
        val dp = grid / unit
        val room = w - 2 * PAD / dp
        val box = android.graphics.Rect()
        letters.textSize = 100f
        letters.getTextBounds(time, 0, time.length, box)
        letters.textSize = 100f * min(room / box.width(), (h - 2 * PAD / dp) / box.height())
        letters.getTextBounds(time, 0, time.length, box)
        val x = (w - box.width()) / 2f - box.left
        val y = (h - box.height()) / 2f - box.top
        val mask = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        Canvas(mask).drawText(time, x, y, letters)
        val pixels = IntArray(w * h)
        mask.getPixels(pixels, 0, w, 0, 0, w, h)
        val coverage = FloatArray(w * h) { (pixels[it] ushr 24) / 255f }
        var depth = LockField.distance(coverage, w, h)
        repeat(3) { depth = LockField.soften(depth, w, h) }
        val data = ByteBuffer.allocateDirect(w * h * 8).order(ByteOrder.nativeOrder())
        for (i in 0 until w * h) {
            val c = i % w
            val r = i / w
            val dx = depth[r * w + min(c + 1, w - 1)] - depth[r * w + max(c - 1, 0)]
            val dy = depth[min(r + 1, h - 1) * w + c] - depth[max(r - 1, 0) * w + c]
            val n = max(hypot(dx, dy), 0.02f)
            data.putShort(Half.toHalf(depth[i] * dp + SWELL))
            data.putShort(Half.toHalf(-dx / n))
            data.putShort(Half.toHalf(-dy / n))
            data.putShort(Half.toHalf(1f))
        }
        data.rewind()
        val field = Bitmap.createBitmap(w, h, Bitmap.Config.RGBA_F16)
        field.copyPixelsFromBuffer(data)
        // Raw values: color management must not touch them.
        glass.setInputBuffer(
            "field",
            BitmapShader(field, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP)
                .apply { filterMode = BitmapShader.FILTER_MODE_LINEAR },
        )
        glass.setFloatUniform("grid", grid)
        val top = (y + box.top) * grid - SWELL * unit
        val bottom = (y + box.bottom) * grid + SWELL * unit
        glass.setFloatUniform("ink", top, bottom)
    }
}

/** An exact Euclidean distance transform in two passes, positive inside the shape. */
internal object LockField {
    private const val FAR = 1e12f

    fun distance(coverage: FloatArray, w: Int, h: Int): FloatArray {
        val out = FloatArray(w * h) { if (coverage[it] >= 0.5f) 0f else FAR }
        val inside = FloatArray(w * h) { if (coverage[it] >= 0.5f) FAR else 0f }
        transform(out, w, h)
        transform(inside, w, h)
        return FloatArray(w * h) {
            val c = coverage[it]
            // An edge pixel's own coverage places the edge within it.
            if (c > 0.02f && c < 0.98f) c - 0.5f
            else if (c >= 0.5f) sqrt(min(inside[it], 1e8f)) - 0.5f
            else 0.5f - sqrt(min(out[it], 1e8f))
        }
    }

    private fun transform(f: FloatArray, w: Int, h: Int) {
        val n = max(w, h)
        val line = FloatArray(n)
        val at = IntArray(n)
        val edge = FloatArray(n + 1)
        for (x in 0 until w) sweep(f, x, w, h, line, at, edge)
        for (y in 0 until h) sweep(f, y * w, 1, w, line, at, edge)
    }

    private fun sweep(f: FloatArray, start: Int, step: Int, n: Int, line: FloatArray, at: IntArray, edge: FloatArray) {
        for (i in 0 until n) line[i] = f[start + i * step]
        var k = 0
        at[0] = 0
        edge[0] = Float.NEGATIVE_INFINITY
        edge[1] = Float.POSITIVE_INFINITY
        for (q in 1 until n) {
            var s = meet(line, q, at[k])
            while (s <= edge[k]) {
                k--
                s = meet(line, q, at[k])
            }
            k++
            at[k] = q
            edge[k] = s
            edge[k + 1] = Float.POSITIVE_INFINITY
        }
        k = 0
        for (q in 0 until n) {
            while (edge[k + 1] < q) k++
            val d = (q - at[k]).toFloat()
            f[start + q * step] = d * d + line[at[k]]
        }
    }

    private fun meet(line: FloatArray, q: Int, p: Int): Float =
        ((line[q].toDouble() + q * q - line[p] - p * p) / (2.0 * (q - p))).toFloat()

    fun soften(f: FloatArray, w: Int, h: Int): FloatArray {
        val side = FloatArray(f.size) { i ->
            val x = i % w
            (f[i - min(x, 1)] + 2 * f[i] + f[i + if (x < w - 1) 1 else 0]) / 4
        }
        return FloatArray(f.size) { i ->
            val y = i / w
            (side[if (y > 0) i - w else i] + 2 * side[i] + side[if (y < h - 1) i + w else i]) / 4
        }
    }
}

/** The pane behind the controls. */
internal class LockPanel(context: Context, private val paper: LockPaper) : LinearLayout(context) {
    private companion object {
        const val RADIUS = 34f
        const val GLASS = OPTICS + """
uniform float2 size;
uniform float radius;

float outline(float2 p) {
    float2 q = abs(p) - size * 0.5 + radius;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
}

half4 main(float2 at) {
    float2 p = at - size * 0.5;
    float far = outline(p);
    float cover = clamp(0.5 - far, 0.0, 1.0);
    if (cover <= 0.0) return half4(0.0);
    float2 outward = float2(
        outline(p + float2(1.0, 0.0)) - outline(p - float2(1.0, 0.0)),
        outline(p + float2(0.0, 1.0)) - outline(p - float2(0.0, 1.0))
    );
    outward /= max(length(outward), 0.001);
    float depth = -far / unit;
    // Frosted in the middle for the text, clear at the rim where it bends.
    float haze = 0.62 + 0.38 * smoothstep(0.0, 14.0, depth);
    float3 glass = through(at, outward, depth, 16.0, 30.0, haze);
    glass = mix(glass, glass * 0.58, smoothstep(0.0, 10.0, depth));
    glass += rim(outward, depth, 1.3) * 0.42;
    return half4(half3(clamp(glass, 0.0, 1.0) * cover), half(cover));
}
"""
    }

    private val glass = RuntimeShader(GLASS)
    private val paint = Paint().apply { shader = glass }

    init {
        setWillNotDraw(false)
    }

    override fun onDraw(canvas: Canvas) {
        paper.behind(glass, this)
        glass.setFloatUniform("size", width.toFloat(), height.toFloat())
        glass.setFloatUniform("radius", RADIUS * resources.displayMetrics.density)
        canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), paint)
    }
}

/** Girabrani's wave as a system seek bar, so touch, keys and screen readers work as usual. */
internal class LockSeek(context: Context) : SeekBar(context) {
    var onSeek: (Long) -> Unit = {}
    private val unit = resources.displayMetrics.density
    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeWidth = 3 * unit
        color = Color.WHITE
    }
    private val solid = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
    private val wave = Path()
    private val handle = RectF()
    private var held = false

    init {
        background = null
        setPadding(0, 0, 0, 0)
        contentDescription = context.getString(R.string.lock_seek)
        setOnSeekBarChangeListener(object : OnSeekBarChangeListener {
            override fun onProgressChanged(bar: SeekBar, value: Int, touched: Boolean) {
                // Keys and screen readers move the bar without holding it.
                if (touched && !held) onSeek(value.toLong())
            }

            override fun onStartTrackingTouch(bar: SeekBar) {
                held = true
            }

            override fun onStopTrackingTouch(bar: SeekBar) {
                held = false
                onSeek(progress.toLong())
            }
        })
    }

    /** Returns the position to display, which follows the finger while it holds the bar. */
    fun show(position: Long, length: Long): Long {
        max = length.toInt().coerceAtLeast(1)
        keyProgressIncrement = 5000
        if (!held) progress = position.toInt()
        return progress.toLong()
    }

    override fun onDraw(canvas: Canvas) {
        val mid = height / 2f
        val inset = 3 * unit
        val span = width - 2 * inset
        val edge = inset + span * progress / max
        val end = edge - 7 * unit
        if (end > inset) {
            wave.rewind()
            wave.moveTo(inset, mid)
            var x = inset
            while (x < end) {
                x = min(x + 1.5f * unit, end)
                val room = min(x - inset, end - x) / (13 * unit)
                val y = 5 * unit * min(room, 1f) * sin((x - inset) * 2 * PI.toFloat() / (32 * unit))
                wave.lineTo(x, mid + y)
            }
            stroke.alpha = 255
            canvas.drawPath(wave, stroke)
        }
        stroke.alpha = 80
        if (edge + 7 * unit < width - inset) canvas.drawLine(edge + 7 * unit, mid, width - inset, mid, stroke)
        val (w, h) = if (held) 8f to 28f else 5f to 24f
        handle.set(edge - w / 2 * unit, mid - h / 2 * unit, edge + w / 2 * unit, mid + h / 2 * unit)
        canvas.drawRoundRect(handle, w / 2 * unit, w / 2 * unit, solid)
    }
}
