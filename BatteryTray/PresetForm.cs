namespace BatteryTray;

/// <summary>
/// Small window to add or edit one profile. Sizes are logical 96-DPI pixels, as in SettingsForm.
/// Closes with OK (save), Abort (delete) or Cancel.
/// </summary>
internal sealed class PresetForm : Form
{
    private readonly TextBox _name = new() { Width = 200, MaxLength = 40, Anchor = AnchorStyles.Left };
    private readonly NumericUpDown _percent = new() { Minimum = BrightnessPreset.MinPercent, Maximum = 100, Width = 70, Anchor = AnchorStyles.Left };

    private readonly ComboBox _plan = new() { DropDownStyle = ComboBoxStyle.DropDownList, Width = 200, Anchor = AnchorStyles.Left, DisplayMember = nameof(PlanChoice.Name) };

    private sealed record PlanChoice(Guid? Id, string Name);

    public Guid? PowerPlan => ((PlanChoice)_plan.SelectedItem!).Id;
    public string PresetName => _name.Text.Trim();
    public int Percent => (int)_percent.Value;

    public PresetForm(string title, BrightnessPreset preset, bool canRename, bool canDelete)
    {
        SuspendLayout();
        AutoScaleDimensions = new SizeF(96F, 96F);
        AutoScaleMode = AutoScaleMode.Dpi;

        Text = title;
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        MinimizeBox = false;
        ShowIcon = false;
        StartPosition = FormStartPosition.CenterScreen;
        AutoSize = true;
        AutoSizeMode = AutoSizeMode.GrowAndShrink;
        Padding = new Padding(12);

        _name.Text = preset.Name;
        _name.Enabled = canRename;
        _percent.Value = preset.Percent;

        var choices = PowerPlans.List().Select(p => new PlanChoice(p.Id, p.Name)).Prepend(new(null, "Do not change")).ToList();
        // Keep a plan that Windows no longer has, so an edit of the name does not silently drop it.
        if (choices.All(c => c.Id != preset.PowerPlan))
            choices.Add(new(preset.PowerPlan, "(not available)"));
        _plan.Items.AddRange(choices.ToArray());
        _plan.SelectedIndex = choices.FindIndex(c => c.Id == preset.PowerPlan);

        var save = DialogButton("Save", DialogResult.OK);
        var cancel = DialogButton("Cancel", DialogResult.Cancel);
        save.Enabled = PresetName.Length > 0;
        _name.TextChanged += (_, _) => save.Enabled = PresetName.Length > 0;
        AcceptButton = save;
        CancelButton = cancel;

        var buttons = new FlowLayoutPanel { AutoSize = true, WrapContents = false, Anchor = AnchorStyles.Right, Margin = new Padding(0, 8, 0, 0) };
        if (canDelete)
            buttons.Controls.Add(DialogButton("Delete", DialogResult.Abort));
        buttons.Controls.Add(save);
        buttons.Controls.Add(cancel);

        var grid = new TableLayoutPanel { ColumnCount = 2, AutoSize = true, Dock = DockStyle.Fill };
        grid.Controls.Add(new Label { Text = "Name", AutoSize = true, Anchor = AnchorStyles.Left }, 0, 0);
        grid.Controls.Add(_name, 1, 0);
        grid.Controls.Add(new Label { Text = "Brightness (%)", AutoSize = true, Anchor = AnchorStyles.Left }, 0, 1);
        grid.Controls.Add(_percent, 1, 1);
        grid.Controls.Add(new Label { Text = "Power plan", AutoSize = true, Anchor = AnchorStyles.Left }, 0, 2);
        grid.Controls.Add(_plan, 1, 2);
        grid.Controls.Add(buttons, 0, 3);
        grid.SetColumnSpan(buttons, 2);
        Controls.Add(grid);

        ResumeLayout(false);
        PerformLayout();
        ActiveControl = canRename ? _name : _percent;
    }

    private static Button DialogButton(string text, DialogResult result) => new()
    {
        Text = text,
        DialogResult = result,
        AutoSize = true,
        MinimumSize = new Size(80, 0),
        UseVisualStyleBackColor = true,
    };
}
