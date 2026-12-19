import QtQuick 2.0
import calamares.slideshow 1.0

Presentation {
    id: presentation

    function nextSlide() {
        presentation.goToNextSlide();
    }

    Timer {
        id: advanceTimer
        interval: 9000
        running: presentation.activatedInCalamares
        repeat: true
        onTriggered: nextSlide()
    }

    // Slayt 1: Ankora Linux 5.1.2 (Bora)
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#090d16"

            Image {
                anchors.fill: parent
                source: "slide-1.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.42
            }

            Rectangle {
                anchors.fill: parent
                gradient: Gradient {
                    GradientStop { position: 0.0; color: "#cc090d16" }
                    GradientStop { position: 0.6; color: "#990f172a" }
                    GradientStop { position: 1.0; color: "#ee090d16" }
                }
            }

            Column {
                anchors.centerIn: parent
                width: parent.width * 0.82
                spacing: 14

                Image {
                    source: "logo.png"
                    width: 72
                    height: 72
                    fillMode: Image.PreserveAspectFit
                    anchors.horizontalCenter: parent.horizontalCenter
                }

                Text {
                    text: "Ankora Linux 5.1.2 (Bora)"
                    color: "#f8fafc"
                    font.pixelSize: 28
                    font.bold: true
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Hafif, hızlı ve modern masaüstü deneyimi. Kurulum tamamlanırken sisteminiz sizin için hazırlanıyor."
                    color: "#cbd5e1"
                    font.pixelSize: 15
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }

    // Slayt 2: AyazDE, KDE Plasma 6 ve Xfce
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#090d16"

            Image {
                anchors.fill: parent
                source: "slide-2.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.45
            }

            Rectangle {
                anchors.fill: parent
                color: "#a60b1120"
            }

            Column {
                anchors.centerIn: parent
                width: parent.width * 0.82
                spacing: 14

                Text {
                    text: "Üç Masaüstü, Tek Sistem"
                    color: "#38bdf8"
                    font.pixelSize: 26
                    font.bold: true
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Kendi geliştirdiğimiz AyazDE, modern cam efektli KDE Plasma 6 ve hafif Xfce oturumları ile donanımınıza en uygun arayüzü seçin."
                    color: "#e2e8f0"
                    font.pixelSize: 15
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }

    // Slayt 3: Ankora AI
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#090d16"

            Image {
                anchors.fill: parent
                source: "slide-3.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.45
            }

            Rectangle {
                anchors.fill: parent
                color: "#a60b1120"
            }

            Column {
                anchors.centerIn: parent
                width: parent.width * 0.82
                spacing: 14

                Text {
                    text: "Ankora AI Masaüstünde"
                    color: "#38bdf8"
                    font.pixelSize: 26
                    font.bold: true
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Görev çubuğundan tek tıkla ulaşılabilen Ankora AI, sistem ayarlarında, uygulama kurulumunda ve günlük işlerde yanınızda."
                    color: "#e2e8f0"
                    font.pixelSize: 15
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }

    // Slayt 4: Öğrenci, Geliştirici ve Akıllı Tahta Profilleri
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#090d16"

            Image {
                anchors.fill: parent
                source: "slide-4.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.45
            }

            Rectangle {
                anchors.fill: parent
                color: "#a60b1120"
            }

            Column {
                anchors.centerIn: parent
                width: parent.width * 0.82
                spacing: 14

                Text {
                    text: "Okul, Geliştirme ve Günlük Kullanım"
                    color: "#38bdf8"
                    font.pixelSize: 26
                    font.bold: true
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Fatih Kalem ve akıllı tahta dokunmatik desteği, Yazılım Merkezi ve Flathub entegrasyonu ile ihtiyacınız olan araçlar elinizin altında."
                    color: "#e2e8f0"
                    font.pixelSize: 15
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }

    // Slayt 5: Gizlilik ve Hız
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#090d16"

            Image {
                anchors.fill: parent
                source: "slide-5.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.45
            }

            Rectangle {
                anchors.fill: parent
                color: "#a60b1120"
            }

            Column {
                anchors.centerIn: parent
                width: parent.width * 0.82
                spacing: 14

                Text {
                    text: "Gizlilik, Sadelik ve Hız"
                    color: "#38bdf8"
                    font.pixelSize: 26
                    font.bold: true
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "SysVinit tabanlı hafif mimari, ZRAM bellek optimizasyonu ve telemetrisiz yapı ile eski ve yeni tüm bilgisayarlarda akıcı çalışır."
                    color: "#e2e8f0"
                    font.pixelSize: 15
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }
}
