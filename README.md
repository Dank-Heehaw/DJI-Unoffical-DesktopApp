// Project Notes

Approach:  

1) I started by asking the AI to sanity-check the idea (reverse engineer android application, build windows application that follows the same conventions) and lay out a plan rather than diving in blindly. 
2) Then, I grabbed the official Android APK, used REA (https://github.com/morluto/rea) to unpack/analyze it, and had the AI agent figure out how the app communicates with the headphones.
Back then, Claude didn't have all the restrictions it has now; if I were doing it today, I'd probably use Gemini Neon or Deepseek V4.1 Flash 1214. I do want to mention that I originally built it as a native desktop application 
(Rust + egui) and only added the web app later as a stopgap for Linux support 
(going native first is much easier for the AI to test and iterate on directly). 

Connectivity: Just make sure the DJI mic is paired to your computer, and check whether it communicates over USB or Bluetooth so you know which browser API to target (e.g., WebUSB vs. Web Bluetooth).

Risks: Android apps are usually straightforward to read, so if you can clearly trace the protocol, the risks are minimal. However, if the device accepts malformed writes without validating them, there's always a chance of bricking it.
Firmware: No firmware reverse engineering was needed. The AI only reverse-engineered how the companion app communicates with the headphones.

Before releasing mine, I tested everything thoroughly on my own, to make sure there are no weird behaviors or bugs. I'd definitely recommend you do the same, especially if there are commands that change settings or write state, before publicly releasing it.

I think that's all. If you run into anything or have more questions, you can always contact me, I'll be here.


REA Markdown




Credits to Bogdan-Mihai Mosteanu for his help and advice

