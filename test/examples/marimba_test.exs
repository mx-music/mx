defmodule Mx.Examples.MarimbaTest do
  use ExUnit.Case, async: true, group: :engine

  import ExUnit.CaptureIO

  @song "examples/solo/marimba.exs"

  test "the solo plays only the marimba" do
    for pass <- 0..5 do
      assert Regex.scan(~r/^(\w+), pass /m, print(pass), capture: :all_but_first) == [["marimba"]]
    end

    refute print(0) =~ "sample "
  end

  test "the sweep runs from F1 to C7 and back" do
    sweep = print(0)
    assert sweep =~ ~r/\nbeat 0 +play 29 vel: 0.6, amp: 0.5\n/
    assert sweep =~ ~r/play 96 vel: 0.6, amp: 0.5\n/
    assert sweep =~ ~r/play 29 vel: 0.6, amp: 0.5\n\z/
  end

  test "the melody is rolled by two mallets in turn over a bass bar" do
    assert print(1) =~
             ~r/\nbeat 0 +play 36 vel: 0.7, amp: 0.5\nbeat 0 +play 76 vel: 0.5, amp: 0.5\nbeat 0.125 +play 67 vel: 0.4, amp: 0.5\nbeat 0.25 +play 76 vel: 0.5, amp: 0.5\n/
  end

  test "the low bars and then the high ones play the same arpeggio" do
    assert print(3) =~
             ~r/\nbeat 0 +play 36 vel: 0.7, amp: 0.5\n.*\nbeat 4 +play 84 vel: 0.7, amp: 0.5\n/s
  end

  test "the examples guide points to the solo, and the synth designs license names the recordings" do
    assert File.read!("documentation/examples.md") =~ "examples/solo/marimba.exs"
    assert File.read!("LICENSE-designs.md") =~ "The marimba is measured"
  end

  @tag :timing
  @tag :tmp_dir
  @tag timeout: 200_000
  test "a minute of the solo renders without reaching full scale", %{tmp_dir: dir} do
    out = Path.join(dir, "solo.wav")
    args = [@song, "--render", out, "--seconds", "60"]
    report = capture_io(fn -> Mix.Tasks.Mx.Play.run(args) end)
    assert report =~ "Recorded "

    assert %{peak: peak, clips: 0} = Mx.Recording.level(out)
    assert peak < -0.1
  end

  defp print(pass) do
    pass = Integer.to_string(pass)
    capture_io(fn -> Mix.Tasks.Mx.Print.run([@song, "--pass", pass]) end)
  end
end
