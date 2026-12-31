namespace BatteryTray;

/// <summary>
/// Finds out when the battery level reaches or passes a 10% step (100, 90 ... 10), also when the
/// level skips the exact number, for example from 71% to 69% or while the PC sleeps.
/// </summary>
internal sealed class StepTracker
{
    // The level can go back and forth around a step (80, 81, 80). Tell about the same step again
    // only after the level was more than this far away from it.
    private const int RepeatMargin = 3;

    private int? _previous;
    private int? _lastStep;

    /// <summary>Returns the step to tell about, or null. The first call only records the level.</summary>
    public int? Update(int percent)
    {
        int? previous = _previous;
        _previous = percent;
        if (previous is not int from)
        {
            _lastStep = percent % 10 == 0 ? percent : null;
            return null;
        }

        // The step nearest to the new level, if several were passed at once.
        int? step = percent < from ? (percent + 9) / 10 * 10 : percent / 10 * 10;
        bool passed = percent < from ? step < from : step > from;
        if (!passed || step < 10 || step == _lastStep)
            step = null;

        if (step != null)
            _lastStep = step;
        else if (_lastStep is int last && Math.Abs(percent - last) > RepeatMargin)
            _lastStep = null;
        return step;
    }
}
