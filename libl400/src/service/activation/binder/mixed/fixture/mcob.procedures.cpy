*> Generated paragraphs; main flow must return before this COPY.
MCOB-CHECK.
    MOVE 0 TO MCOB-STATUS
    IF MCOB-SCHEMA NOT = MCOB-EXPECTED-SCHEMA
        MOVE 5 TO MCOB-STATUS
    END-IF.
MCOB-INIT.
    MOVE LOW-VALUES TO MCOB-RECORD
    MOVE MCOB-EXPECTED-SCHEMA TO MCOB-SCHEMA
    MOVE 0 TO MCOB-STATUS MCOB-LENGTH
    MOVE LOW-VALUES TO MCOB-VALUE.
MCOB-GET-P0.
    PERFORM MCOB-CHECK
    IF MCOB-STATUS = 0
        COMPUTE MCOB-LENGTH =
            FUNCTION ORD(MCOB-F-P0-LEN-LO) - 1 +
            256 * (FUNCTION ORD(MCOB-F-P0-LEN-HI) - 1)
        END-COMPUTE
        IF MCOB-LENGTH > MCOB-F-P0-WIDTH
            MOVE 5 TO MCOB-STATUS
        ELSE
            PERFORM VARYING MCOB-INDEX FROM 1 BY 1
                UNTIL MCOB-INDEX > MCOB-F-P0-WIDTH
                    OR MCOB-STATUS NOT = 0
                COMPUTE MCOB-OCTET =
                    FUNCTION ORD(MCOB-F-P0-TEXT(MCOB-INDEX:1)) - 1
                END-COMPUTE
                IF MCOB-INDEX <= MCOB-LENGTH
                    IF MCOB-OCTET < 32 OR MCOB-OCTET > 126
                        MOVE 5 TO MCOB-STATUS
                    END-IF
                ELSE
                    IF MCOB-OCTET NOT = 0
                        MOVE 5 TO MCOB-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF MCOB-STATUS = 0
                MOVE LOW-VALUES TO MCOB-VALUE
                IF MCOB-LENGTH > 0
                    MOVE MCOB-F-P0-TEXT(1:MCOB-LENGTH)
                        TO MCOB-VALUE(1:MCOB-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
MCOB-SET-P0.
    PERFORM MCOB-CHECK
    IF MCOB-STATUS = 0
        IF MCOB-LENGTH > MCOB-F-P0-WIDTH
            MOVE 4 TO MCOB-STATUS
        ELSE
            PERFORM VARYING MCOB-INDEX FROM 1 BY 1
                UNTIL MCOB-INDEX > MCOB-LENGTH
                    OR MCOB-STATUS NOT = 0
                COMPUTE MCOB-OCTET =
                    FUNCTION ORD(MCOB-VALUE(MCOB-INDEX:1)) - 1
                END-COMPUTE
                IF MCOB-OCTET < 32 OR MCOB-OCTET > 126
                    MOVE 5 TO MCOB-STATUS
                END-IF
            END-PERFORM
            IF MCOB-STATUS = 0
                MOVE LOW-VALUES TO MCOB-F-P0-TEXT
                IF MCOB-LENGTH > 0
                    MOVE MCOB-VALUE(1:MCOB-LENGTH)
                        TO MCOB-F-P0-TEXT(1:MCOB-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(MCOB-LENGTH, 256) + 1)
                    TO MCOB-F-P0-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(MCOB-LENGTH / 256) + 1)
                    TO MCOB-F-P0-LEN-HI
            END-IF
        END-IF
    END-IF.
MCOB-GET-P1.
    PERFORM MCOB-CHECK
    IF MCOB-STATUS = 0
        COMPUTE MCOB-LENGTH =
            FUNCTION ORD(MCOB-F-P1-LEN-LO) - 1 +
            256 * (FUNCTION ORD(MCOB-F-P1-LEN-HI) - 1)
        END-COMPUTE
        IF MCOB-LENGTH > MCOB-F-P1-WIDTH
            MOVE 5 TO MCOB-STATUS
        ELSE
            PERFORM VARYING MCOB-INDEX FROM 1 BY 1
                UNTIL MCOB-INDEX > MCOB-F-P1-WIDTH
                    OR MCOB-STATUS NOT = 0
                COMPUTE MCOB-OCTET =
                    FUNCTION ORD(MCOB-F-P1-TEXT(MCOB-INDEX:1)) - 1
                END-COMPUTE
                IF MCOB-INDEX <= MCOB-LENGTH
                    IF MCOB-OCTET < 32 OR MCOB-OCTET > 126
                        MOVE 5 TO MCOB-STATUS
                    END-IF
                ELSE
                    IF MCOB-OCTET NOT = 0
                        MOVE 5 TO MCOB-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF MCOB-STATUS = 0
                MOVE LOW-VALUES TO MCOB-VALUE
                IF MCOB-LENGTH > 0
                    MOVE MCOB-F-P1-TEXT(1:MCOB-LENGTH)
                        TO MCOB-VALUE(1:MCOB-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
MCOB-SET-P1.
    PERFORM MCOB-CHECK
    IF MCOB-STATUS = 0
        IF MCOB-LENGTH > MCOB-F-P1-WIDTH
            MOVE 4 TO MCOB-STATUS
        ELSE
            PERFORM VARYING MCOB-INDEX FROM 1 BY 1
                UNTIL MCOB-INDEX > MCOB-LENGTH
                    OR MCOB-STATUS NOT = 0
                COMPUTE MCOB-OCTET =
                    FUNCTION ORD(MCOB-VALUE(MCOB-INDEX:1)) - 1
                END-COMPUTE
                IF MCOB-OCTET < 32 OR MCOB-OCTET > 126
                    MOVE 5 TO MCOB-STATUS
                END-IF
            END-PERFORM
            IF MCOB-STATUS = 0
                MOVE LOW-VALUES TO MCOB-F-P1-TEXT
                IF MCOB-LENGTH > 0
                    MOVE MCOB-VALUE(1:MCOB-LENGTH)
                        TO MCOB-F-P1-TEXT(1:MCOB-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(MCOB-LENGTH, 256) + 1)
                    TO MCOB-F-P1-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(MCOB-LENGTH / 256) + 1)
                    TO MCOB-F-P1-LEN-HI
            END-IF
        END-IF
    END-IF.
MCOB-GET-P2.
    PERFORM MCOB-CHECK
    IF MCOB-STATUS = 0
        COMPUTE MCOB-LENGTH =
            FUNCTION ORD(MCOB-F-P2-LEN-LO) - 1 +
            256 * (FUNCTION ORD(MCOB-F-P2-LEN-HI) - 1)
        END-COMPUTE
        IF MCOB-LENGTH > MCOB-F-P2-WIDTH
            MOVE 5 TO MCOB-STATUS
        ELSE
            PERFORM VARYING MCOB-INDEX FROM 1 BY 1
                UNTIL MCOB-INDEX > MCOB-F-P2-WIDTH
                    OR MCOB-STATUS NOT = 0
                COMPUTE MCOB-OCTET =
                    FUNCTION ORD(MCOB-F-P2-TEXT(MCOB-INDEX:1)) - 1
                END-COMPUTE
                IF MCOB-INDEX <= MCOB-LENGTH
                    IF MCOB-OCTET < 32 OR MCOB-OCTET > 126
                        MOVE 5 TO MCOB-STATUS
                    END-IF
                ELSE
                    IF MCOB-OCTET NOT = 0
                        MOVE 5 TO MCOB-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF MCOB-STATUS = 0
                MOVE LOW-VALUES TO MCOB-VALUE
                IF MCOB-LENGTH > 0
                    MOVE MCOB-F-P2-TEXT(1:MCOB-LENGTH)
                        TO MCOB-VALUE(1:MCOB-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
MCOB-SET-P2.
    PERFORM MCOB-CHECK
    IF MCOB-STATUS = 0
        IF MCOB-LENGTH > MCOB-F-P2-WIDTH
            MOVE 4 TO MCOB-STATUS
        ELSE
            PERFORM VARYING MCOB-INDEX FROM 1 BY 1
                UNTIL MCOB-INDEX > MCOB-LENGTH
                    OR MCOB-STATUS NOT = 0
                COMPUTE MCOB-OCTET =
                    FUNCTION ORD(MCOB-VALUE(MCOB-INDEX:1)) - 1
                END-COMPUTE
                IF MCOB-OCTET < 32 OR MCOB-OCTET > 126
                    MOVE 5 TO MCOB-STATUS
                END-IF
            END-PERFORM
            IF MCOB-STATUS = 0
                MOVE LOW-VALUES TO MCOB-F-P2-TEXT
                IF MCOB-LENGTH > 0
                    MOVE MCOB-VALUE(1:MCOB-LENGTH)
                        TO MCOB-F-P2-TEXT(1:MCOB-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(MCOB-LENGTH, 256) + 1)
                    TO MCOB-F-P2-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(MCOB-LENGTH / 256) + 1)
                    TO MCOB-F-P2-LEN-HI
            END-IF
        END-IF
    END-IF.
MCOB-GET-P3.
    PERFORM MCOB-CHECK
    IF MCOB-STATUS = 0
        COMPUTE MCOB-LENGTH =
            FUNCTION ORD(MCOB-F-P3-LEN-LO) - 1 +
            256 * (FUNCTION ORD(MCOB-F-P3-LEN-HI) - 1)
        END-COMPUTE
        IF MCOB-LENGTH > MCOB-F-P3-WIDTH
            MOVE 5 TO MCOB-STATUS
        ELSE
            PERFORM VARYING MCOB-INDEX FROM 1 BY 1
                UNTIL MCOB-INDEX > MCOB-F-P3-WIDTH
                    OR MCOB-STATUS NOT = 0
                COMPUTE MCOB-OCTET =
                    FUNCTION ORD(MCOB-F-P3-TEXT(MCOB-INDEX:1)) - 1
                END-COMPUTE
                IF MCOB-INDEX <= MCOB-LENGTH
                    IF MCOB-OCTET < 32 OR MCOB-OCTET > 126
                        MOVE 5 TO MCOB-STATUS
                    END-IF
                ELSE
                    IF MCOB-OCTET NOT = 0
                        MOVE 5 TO MCOB-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF MCOB-STATUS = 0
                MOVE LOW-VALUES TO MCOB-VALUE
                IF MCOB-LENGTH > 0
                    MOVE MCOB-F-P3-TEXT(1:MCOB-LENGTH)
                        TO MCOB-VALUE(1:MCOB-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
MCOB-SET-P3.
    PERFORM MCOB-CHECK
    IF MCOB-STATUS = 0
        IF MCOB-LENGTH > MCOB-F-P3-WIDTH
            MOVE 4 TO MCOB-STATUS
        ELSE
            PERFORM VARYING MCOB-INDEX FROM 1 BY 1
                UNTIL MCOB-INDEX > MCOB-LENGTH
                    OR MCOB-STATUS NOT = 0
                COMPUTE MCOB-OCTET =
                    FUNCTION ORD(MCOB-VALUE(MCOB-INDEX:1)) - 1
                END-COMPUTE
                IF MCOB-OCTET < 32 OR MCOB-OCTET > 126
                    MOVE 5 TO MCOB-STATUS
                END-IF
            END-PERFORM
            IF MCOB-STATUS = 0
                MOVE LOW-VALUES TO MCOB-F-P3-TEXT
                IF MCOB-LENGTH > 0
                    MOVE MCOB-VALUE(1:MCOB-LENGTH)
                        TO MCOB-F-P3-TEXT(1:MCOB-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(MCOB-LENGTH, 256) + 1)
                    TO MCOB-F-P3-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(MCOB-LENGTH / 256) + 1)
                    TO MCOB-F-P3-LEN-HI
            END-IF
        END-IF
    END-IF.
MCOB-GET-RESULT.
    PERFORM MCOB-CHECK
    IF MCOB-STATUS = 0
        COMPUTE MCOB-LENGTH =
            FUNCTION ORD(MCOB-F-RESULT-LEN-LO) - 1 +
            256 * (FUNCTION ORD(MCOB-F-RESULT-LEN-HI) - 1)
        END-COMPUTE
        IF MCOB-LENGTH > MCOB-F-RESULT-WIDTH
            MOVE 5 TO MCOB-STATUS
        ELSE
            PERFORM VARYING MCOB-INDEX FROM 1 BY 1
                UNTIL MCOB-INDEX > MCOB-F-RESULT-WIDTH
                    OR MCOB-STATUS NOT = 0
                COMPUTE MCOB-OCTET =
                    FUNCTION ORD(MCOB-F-RESULT-TEXT(MCOB-INDEX:1)) - 1
                END-COMPUTE
                IF MCOB-INDEX <= MCOB-LENGTH
                    IF MCOB-OCTET < 32 OR MCOB-OCTET > 126
                        MOVE 5 TO MCOB-STATUS
                    END-IF
                ELSE
                    IF MCOB-OCTET NOT = 0
                        MOVE 5 TO MCOB-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF MCOB-STATUS = 0
                MOVE LOW-VALUES TO MCOB-VALUE
                IF MCOB-LENGTH > 0
                    MOVE MCOB-F-RESULT-TEXT(1:MCOB-LENGTH)
                        TO MCOB-VALUE(1:MCOB-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
MCOB-SET-RESULT.
    PERFORM MCOB-CHECK
    IF MCOB-STATUS = 0
        IF MCOB-LENGTH > MCOB-F-RESULT-WIDTH
            MOVE 4 TO MCOB-STATUS
        ELSE
            PERFORM VARYING MCOB-INDEX FROM 1 BY 1
                UNTIL MCOB-INDEX > MCOB-LENGTH
                    OR MCOB-STATUS NOT = 0
                COMPUTE MCOB-OCTET =
                    FUNCTION ORD(MCOB-VALUE(MCOB-INDEX:1)) - 1
                END-COMPUTE
                IF MCOB-OCTET < 32 OR MCOB-OCTET > 126
                    MOVE 5 TO MCOB-STATUS
                END-IF
            END-PERFORM
            IF MCOB-STATUS = 0
                MOVE LOW-VALUES TO MCOB-F-RESULT-TEXT
                IF MCOB-LENGTH > 0
                    MOVE MCOB-VALUE(1:MCOB-LENGTH)
                        TO MCOB-F-RESULT-TEXT(1:MCOB-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(MCOB-LENGTH, 256) + 1)
                    TO MCOB-F-RESULT-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(MCOB-LENGTH / 256) + 1)
                    TO MCOB-F-RESULT-LEN-HI
            END-IF
        END-IF
    END-IF.

MCOB-FRAME-INIT.
    MOVE MCOB-EXPECTED-CONTRACT TO MCOB-CONTRACT
    PERFORM MCOB-INIT.
MCOB-WORK.
    CALL STATIC "l400_service_cobol_borrowed_work_v1"
        USING BY REFERENCE MCOB-HOST MCOB-WORK-UNITS
        RETURNING MCOB-STATUS
    END-CALL.
