package box.mobile;

import android.animation.TimeInterpolator;
import top.yukonga.miuix.kmp.anim.AccelerateEasing;
import top.yukonga.miuix.kmp.anim.DecelerateEasing;

// Use the stable JVM signatures across Kotlin metadata versions.
final class Motion {
    static final TimeInterpolator ENTER = new DecelerateEasing(1.6f)::transform;
    static final TimeInterpolator PRESS = new AccelerateEasing(1.2f)::transform;
    private Motion() {}
}
